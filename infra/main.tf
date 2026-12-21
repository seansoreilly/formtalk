terraform {
  required_version = ">= 1.9"
  required_providers {
    azurerm = {
      source  = "hashicorp/azurerm"
      version = "~> 4.0"
    }
  }
}

provider "azurerm" {
  subscription_id = var.subscription_id
  features {}
}

data "azurerm_client_config" "current" {}

locals {
  # Names that must be unique across Azure.
  unique = "${var.name}${var.suffix}"
  secrets = {
    GEMINI_API_KEY = "gemini-api-key"
    AZURE_DI_KEY   = "di-key"
    ACCESS_CODE    = "access-code"
  }
}

resource "azurerm_resource_group" "main" {
  name     = "rg-${var.name}"
  location = var.location
}

resource "azurerm_container_registry" "main" {
  name                = "acr${local.unique}"
  resource_group_name = azurerm_resource_group.main.name
  location            = azurerm_resource_group.main.location
  sku                 = "Basic"
}

resource "azurerm_cognitive_account" "documents" {
  name                  = "di-${local.unique}"
  resource_group_name   = azurerm_resource_group.main.name
  location              = coalesce(var.document_location, var.location)
  kind                  = "FormRecognizer"
  sku_name              = var.document_sku
  custom_subdomain_name = "di-${local.unique}"
}

resource "azurerm_user_assigned_identity" "app" {
  name                = "id-${var.name}"
  resource_group_name = azurerm_resource_group.main.name
  location            = azurerm_resource_group.main.location
}

resource "azurerm_role_assignment" "pull" {
  scope                = azurerm_container_registry.main.id
  role_definition_name = "AcrPull"
  principal_id         = azurerm_user_assigned_identity.app.principal_id
}

# Secret values are added by hand, so they never enter Terraform state.
resource "azurerm_key_vault" "main" {
  name                       = "kv-${local.unique}"
  resource_group_name        = azurerm_resource_group.main.name
  location                   = azurerm_resource_group.main.location
  tenant_id                  = data.azurerm_client_config.current.tenant_id
  sku_name                   = "standard"
  rbac_authorization_enabled = true
}

resource "azurerm_role_assignment" "read_secrets" {
  scope                = azurerm_key_vault.main.id
  role_definition_name = "Key Vault Secrets User"
  principal_id         = azurerm_user_assigned_identity.app.principal_id
}

resource "azurerm_role_assignment" "write_secrets" {
  scope                = azurerm_key_vault.main.id
  role_definition_name = "Key Vault Secrets Officer"
  principal_id         = data.azurerm_client_config.current.object_id
}

resource "azurerm_log_analytics_workspace" "main" {
  name                = "log-${var.name}"
  resource_group_name = azurerm_resource_group.main.name
  location            = azurerm_resource_group.main.location
  retention_in_days   = 30
}

resource "azurerm_application_insights" "main" {
  name                = "appi-${var.name}"
  resource_group_name = azurerm_resource_group.main.name
  location            = azurerm_resource_group.main.location
  workspace_id        = azurerm_log_analytics_workspace.main.id
  application_type    = "web"
}

resource "azurerm_container_app_environment" "main" {
  name                       = "cae-${var.name}"
  resource_group_name        = azurerm_resource_group.main.name
  location                   = azurerm_resource_group.main.location
  log_analytics_workspace_id = azurerm_log_analytics_workspace.main.id
}

# Created once the image and the secrets exist. See README.
resource "azurerm_container_app" "main" {
  count                        = var.image == null ? 0 : 1
  name                         = "ca-${var.name}"
  resource_group_name          = azurerm_resource_group.main.name
  container_app_environment_id = azurerm_container_app_environment.main.id
  revision_mode                = "Single"

  identity {
    type         = "UserAssigned"
    identity_ids = [azurerm_user_assigned_identity.app.id]
  }

  registry {
    server   = azurerm_container_registry.main.login_server
    identity = azurerm_user_assigned_identity.app.id
  }

  dynamic "secret" {
    for_each = local.secrets
    content {
      name                = secret.value
      key_vault_secret_id = "${azurerm_key_vault.main.vault_uri}secrets/${secret.value}"
      identity            = azurerm_user_assigned_identity.app.id
    }
  }

  ingress {
    external_enabled = true
    target_port      = 8080
    traffic_weight {
      latest_revision = true
      percentage      = 100
    }
  }

  template {
    min_replicas = 0
    # Sessions live in memory, so every request must reach the same replica.
    max_replicas = 1

    container {
      name   = "formtalk"
      image  = var.image
      cpu    = 0.5
      memory = "1Gi"

      env {
        name  = "TRUST_PROXY"
        value = "true"
      }
      env {
        name  = "AZURE_DI_ENDPOINT"
        value = azurerm_cognitive_account.documents.endpoint
      }
      env {
        name  = "DI_MAX_PAGES"
        value = var.document_sku == "F0" ? "2" : "10"
      }
      env {
        name  = "DI_MAX_MB"
        value = var.document_sku == "F0" ? "4" : "10"
      }
      dynamic "env" {
        for_each = local.secrets
        content {
          name        = env.key
          secret_name = env.value
        }
      }

      liveness_probe {
        transport = "HTTP"
        port      = 8080
        path      = "/api/health"
      }
    }
  }

  depends_on = [azurerm_role_assignment.pull, azurerm_role_assignment.read_secrets]
}
