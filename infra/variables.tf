variable "subscription_id" {
  type        = string
  description = "Azure subscription to deploy into."
}

variable "name" {
  type        = string
  description = "Short name used for every resource."
  default     = "formtalk"
}

variable "suffix" {
  type        = string
  description = "A few lowercase letters or digits that make global names unique."
  validation {
    condition     = can(regex("^[a-z0-9]{3,8}$", var.suffix))
    error_message = "Use 3 to 8 lowercase letters or digits."
  }
}

variable "location" {
  type    = string
  default = "australiaeast"
}

variable "document_location" {
  type        = string
  description = "Region for Document Intelligence, if it differs from location."
  default     = null
}

variable "document_sku" {
  type        = string
  description = "F0 is free and reads 2 pages. S0 is paid and reads whole forms."
  default     = "F0"
  validation {
    condition     = contains(["F0", "S0"], var.document_sku)
    error_message = "Use F0 or S0."
  }
}

variable "image" {
  type        = string
  description = "Image address, such as ghcr.io/OWNER/formtalk:COMMIT. Leave empty for the first apply."
  default     = null
}
