import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);

function assetsDir(): string {
  const here = dirname(fileURLToPath(import.meta.url));
  return join(here, "..", "assets");
}

export function soundPath(kind: "success" | "failure"): string {
  return join(assetsDir(), kind === "success" ? "success.wav" : "failure.wav");
}

/** Plays a bundled WAV. Returns true if playback was started successfully. */
export function playSound(kind: "success" | "failure"): Promise<boolean> {
  return new Promise((resolve) => {
    try {
      const player = require("play-sound")() as {
        play: (
          file: string,
          cb?: (err: Error | null) => void,
        ) => unknown;
      };
      player.play(soundPath(kind), (err) => {
        resolve(!err);
      });
    } catch {
      resolve(false);
    }
  });
}
