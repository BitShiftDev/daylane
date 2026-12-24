import type { CommonTexts } from "../de/common";

export const common: CommonTexts = {
  cancel: "Cancel",
  dismiss: "Dismiss message",
  errors: {
    reauthRequired: "Your sign-in has expired. Please sign in again.",
    network: (reason) => `No connection to Microsoft: ${reason}`,
  },
};
