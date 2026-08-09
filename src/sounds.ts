import { createRequire } from "node:module";
import { soundPath } from "./assets.js";

const require = createRequire(import.meta.url);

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
