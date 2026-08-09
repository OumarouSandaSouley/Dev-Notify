import notifier from "node-notifier";
import type { ResolvedOptions } from "./types.js";
import { playSound } from "./sounds.js";

export type NotifyParams = {
  success: boolean;
  exitCode: number;
  commandLabel: string;
  options: ResolvedOptions;
};

export async function notifyFinished(params: NotifyParams): Promise<void> {
  const { success, exitCode, commandLabel, options } = params;
  const title = success ? options.successTitle : options.failureTitle;
  const message = success
    ? commandLabel
    : `${commandLabel} (exit ${exitCode})`;

  let usedWav = false;
  if (options.sound) {
    usedWav = await playSound(success ? "success" : "failure");
  }

  if (!options.desktop) {
    return;
  }

  await new Promise<void>((resolve) => {
    notifier.notify(
      {
        title,
        message,
        // Native notifier sound only as fallback when WAV playback failed
        sound: options.sound && !usedWav,
        wait: false,
      },
      () => resolve(),
    );
    setTimeout(() => resolve(), 2000);
  });
}
