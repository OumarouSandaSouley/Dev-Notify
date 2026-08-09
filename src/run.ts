import { spawn, type ChildProcess } from "node:child_process";

export type RunResult = {
  exitCode: number;
  durationMs: number;
};

export async function runCommand(
  command: string[],
): Promise<RunResult> {
  if (command.length === 0) {
    throw new Error("No command provided");
  }

  const [cmd, ...args] = command;
  const start = Date.now();
  const isWindows = process.platform === "win32";

  return new Promise((resolve, reject) => {
    const child: ChildProcess = spawn(cmd, args, {
      stdio: "inherit",
      shell: isWindows,
      env: process.env,
    });

    const forwardSignal = (signal: NodeJS.Signals) => {
      if (!child.killed) {
        child.kill(signal);
      }
    };

    const onSigInt = () => forwardSignal("SIGINT");
    const onSigTerm = () => forwardSignal("SIGTERM");

    process.on("SIGINT", onSigInt);
    process.on("SIGTERM", onSigTerm);

    const cleanup = () => {
      process.off("SIGINT", onSigInt);
      process.off("SIGTERM", onSigTerm);
    };

    child.on("error", (err) => {
      cleanup();
      reject(err);
    });

    child.on("close", (code, signal) => {
      cleanup();
      const durationMs = Date.now() - start;
      // If killed by signal, mirror common shell behavior (128 + signal number) when possible
      let exitCode = code ?? 1;
      if (code === null && signal) {
        const signalCodes: Partial<Record<NodeJS.Signals, number>> = {
          SIGINT: 130,
          SIGTERM: 143,
        };
        exitCode = signalCodes[signal] ?? 1;
      }
      resolve({ exitCode, durationMs });
    });
  });
}
