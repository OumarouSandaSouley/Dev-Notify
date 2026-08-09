import notifier from "node-notifier";
import type { ResolvedOptions } from "./types.js";
import { bundledIconPath } from "./assets.js";
import { playSound } from "./sounds.js";
import { APP_USER_MODEL_ID, isShortcutInstalled } from "./windows-shortcut.js";

export type NotifyParams = {
  success: boolean;
  exitCode: number;
  commandLabel: string;
  options: ResolvedOptions;
};

type BaseNotification = {
  title: string;
  message: string;
  icon?: string;
  sound: boolean;
  wait: false;
};

/**
 * Notification fields are platform specific: `appID` only exists on the Windows
 * toaster, `contentImage` only on macOS Notification Center.
 */
function sendDesktopNotification(base: BaseNotification): Promise<void> {
  return new Promise((resolve) => {
    const done = () => resolve();

    if (process.platform === "win32") {
      // An unregistered appID makes Windows drop the toast, so only brand it
      // once the Start Menu shortcut exists.
      const appID = isShortcutInstalled() ? APP_USER_MODEL_ID : undefined;
      notifier.notify({ ...base, appID }, done);
    } else if (process.platform === "darwin") {
      // macOS always shows the initiator's icon, so attach the logo as an image.
      notifier.notify({ ...base, contentImage: base.icon }, done);
    } else {
      notifier.notify(base, done);
    }

    // node-notifier may not call back on every platform; don't block forever
    setTimeout(done, 2000);
  });
}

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

  await sendDesktopNotification({
    title,
    message,
    icon: bundledIconPath(),
    // Native notifier sound only as fallback when WAV playback failed
    sound: options.sound && !usedWav,
    wait: false,
  });
}
