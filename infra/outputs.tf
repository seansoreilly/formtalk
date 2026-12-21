output "registry" {
  value = azurerm_container_registry.main.login_server
}

output "key_vault" {
  value = azurerm_key_vault.main.name
}

output "document_endpoint" {
  value = azurerm_cognitive_account.documents.endpoint
}

output "url" {
  value = one([for app in azurerm_container_app.main : "https://${app.ingress[0].fqdn}"])
}
