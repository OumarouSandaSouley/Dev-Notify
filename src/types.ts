export type DevNotifyConfig = {
  desktop?: boolean;
  sound?: boolean;
  minDuration?: number;
  successTitle?: string;
  failureTitle?: string;
  icon?: string;
};

export type CliFlags = {
  desktop?: boolean;
  sound?: boolean;
  minDuration?: number;
  config?: string;
  successTitle?: string;
  failureTitle?: string;
  icon?: string;
};

export type ResolvedOptions = {
  desktop: boolean;
  sound: boolean;
  minDuration: number;
  successTitle: string;
  failureTitle: string;
  icon?: string;
};

export const DEFAULTS: ResolvedOptions = {
  desktop: true,
  sound: true,
  minDuration: 5,
  successTitle: "Command succeeded",
  failureTitle: "Command failed",
};
