// The web app's texts, in English like the rest of the overlay. Numbers are
// written as elsewhere in the overlay, with a point.
import labels from "@/translations/en/labels.json";
import starmap from "@/translations/en/starmap.json";

type Texts = { [key: string]: string | Texts };
type Values = Record<string, unknown>;

const texts: Texts = {
  ...(starmap as { en: Texts }).en,
  ...(labels as { en: Texts }).en,
  number: { format: { separator: ".", delimiter: "," } },
};

function t(scope: string, values: Values = {}): string {
  let found: string | Texts | undefined = texts;
  for (const key of scope.split(".")) found = typeof found === "object" ? found[key] : undefined;
  // Counted: { one, other }.
  if (typeof found === "object" && "count" in values) found = found[values.count === 1 ? "one" : values.count === 0 && "zero" in found ? "zero" : "other"];
  if (typeof found !== "string") return `[missing "en.${scope}" translation]`;
  return found.replace(/%\{(\w+)\}/g, (_, name: string) => String(values[name] ?? ""));
}

// At most one decimal, and a thin gap that doesn't break between the thousands.
const toNumber = (value?: number | string | null) => {
  const number = Number(value);
  if (!value || !Number.isFinite(number)) return t("labels.notAvailable");
  return (Math.round(number * 10) / 10).toLocaleString("en", { maximumFractionDigits: 1 }).replaceAll(",", "\u202F");
};

const l = (at: string) => new Date(at).toLocaleString([], { dateStyle: "medium", timeStyle: "short" });

export const useI18n = () => ({ t, toNumber, l });
