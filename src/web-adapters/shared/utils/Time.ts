import { zeroPad } from "@/shared/utils/Numbers";

/** As the web app's: "02:05", with hours "01:02:05". */
export const toTime = (seconds: number | undefined) => {
  if (!seconds) return "-:-:-";
  const whole = Math.trunc(seconds);
  const hours = Math.trunc(whole / 3600) % 24;
  return [...(hours ? [hours] : []), Math.trunc(whole / 60) % 60, whole % 60].map(zeroPad).join(":");
};
