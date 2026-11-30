import { spawn } from "node:child_process";
import { createServer, type Server } from "node:http";
import { hostname } from "node:os";
import { saveCredentials } from "./credentials.js";

const LOGIN_TIMEOUT_MS = 5 * 60 * 1000;

export async function login(apiUrl: string): Promise<void> {
  const apiKey = await waitForBrowserKey(apiUrl);
  saveCredentials({ apiKey, apiUrl });
}

function waitForBrowserKey(apiUrl: string): Promise<string> {
  return new Promise((resolve, reject) => {
    let settled = false;
    let server: Server | null = null;

    const finish = (error: Error | null, key?: string) => {
      if (settled) {
        return;
      }
      settled = true;
      clearTimeout(timer);
      server?.close();
      if (error) {
        reject(error);
      } else if (key) {
        resolve(key);
      }
    };

    const timer = setTimeout(() => {
      finish(new Error("timed out waiting for browser login"));
    }, LOGIN_TIMEOUT_MS);

    server = createServer((req, res) => {
      const url = new URL(req.url ?? "/", "http://127.0.0.1");
      if (url.pathname !== "/callback") {
        res.writeHead(404, { "content-type": "text/plain; charset=utf-8" });
        res.end("Not found");
        return;
      }

      const key = url.searchParams.get("key");
      const error = url.searchParams.get("error");
      res.writeHead(200, { "content-type": "text/html; charset=utf-8" });
      if (!key) {
        res.end(
          "<!doctype html><meta charset=\"utf-8\"><title>devnotify</title><p>Could not link this machine. Return to the terminal for details.</p>",
        );
        finish(new Error(error || "browser did not return an API key"));
        return;
      }

      res.end(
        "<!doctype html><meta charset=\"utf-8\"><title>devnotify</title><p>This machine is linked. You can close this tab and return to the terminal.</p>",
      );
      finish(null, key);
    });

    server.on("error", (err) => {
      finish(err);
    });

    server.listen(0, "127.0.0.1", () => {
      const address = server?.address();
      if (!address || typeof address === "string") {
        finish(new Error("could not bind the local login callback"));
        return;
      }
      const link = new URL("/cli/link", apiUrl);
      link.searchParams.set("port", String(address.port));
      link.searchParams.set("hostname", hostname());
      console.log(`devnotify: waiting for login at ${link.toString()}`);
      openBrowser(link.toString());
    });
  });
}

function openBrowser(url: string): void {
  if (process.platform === "win32") {
    // rundll32 keeps the query string intact and uses the default browser.
    spawn("rundll32.exe", ["url.dll,FileProtocolHandler", url], {
      detached: true,
      stdio: "ignore",
      windowsHide: true,
    }).unref();
    return;
  }
  const command = process.platform === "darwin" ? "open" : "xdg-open";
  spawn(command, [url], { detached: true, stdio: "ignore" }).unref();
}
