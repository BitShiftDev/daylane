/** Mandanten, die für Konten statt für eine Organisation stehen. */
const WITHOUT_ORGANISATION = new Set(["common", "consumers", "organizations"]);

/**
 * Seite, auf der jemand aus der IT die App für die ganze Organisation
 * freigibt. Ohne festen Mandanten gilt die Organisation, mit deren Konto sich
 * diese Person dort anmeldet.
 */
export function adminConsentUrl(clientId: string, tenant: string | null): string {
  const organisation = tenant && !WITHOUT_ORGANISATION.has(tenant) ? tenant : "organizations";
  const url = new URL(
    `https://login.microsoftonline.com/${encodeURIComponent(organisation)}/adminconsent`,
  );
  url.searchParams.set("client_id", clientId);
  return url.href;
}
