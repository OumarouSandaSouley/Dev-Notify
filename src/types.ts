export type DevNotifyConfig = {
  desktop?: boolean;
  sound?: boolean;
  minDuration?: number;
  successTitle?: string;
  failureTitle?: string;
  remote?: boolean;
  apiUrl?: string;
};

export type CliFlags = {
  desktop?: boolean;
  sound?: boolean;
  minDuration?: number;
  config?: string;
  successTitle?: string;
  failureTitle?: string;
  remote?: boolean;
  apiUrl?: string;
};

export type ResolvedOptions = {
  desktop: boolean;
  sound: boolean;
  minDuration: number;
  successTitle: string;
  failureTitle: string;
  remote: boolean;
  /** Set only when the config file or a flag chose an API URL. */
  apiUrl?: string;
};

export const DEFAULTS = {
  desktop: true,
  sound: true,
  minDuration: 5,
  successTitle: "Command succeeded",
  failureTitle: "Command failed",
  remote: false,
  apiUrl: "https://devnotify.app",
} as const;
