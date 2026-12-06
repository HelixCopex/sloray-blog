/// <reference types="astro/client" />

declare namespace App {
  interface Locals {
    publicSiteUrl?: string;
    siteIdentity?: import('./lib/schema').components['schemas']['SiteIdentity'];
    theme?: import('./lib/schema').components['schemas']['ThemePackage'];
  }
}
