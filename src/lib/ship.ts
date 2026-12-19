// "ANVL_Carrack" → "Carrack"; variants keep their suffix ("MISC_Prospector_Mining" → "Prospector Mining").
export function shipLabel(className: string): string {
  const parts = className.split("_");
  return (parts.length > 1 && /^[A-Z0-9]{3,5}$/.test(parts[0]) ? parts.slice(1) : parts).join(" ");
}
