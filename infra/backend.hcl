# Where Terraform keeps its state. Not secret: access needs an Azure sign-in with
# Storage Blob Data Contributor on the account. The account was made by hand, outside
# this configuration, so destroying the app can't delete its own state.
resource_group_name  = "rg-formtalk-tfstate"
storage_account_name = "stformtalktfb94afe"
container_name       = "tfstate"
key                  = "formtalk.tfstate"
use_azuread_auth     = true
