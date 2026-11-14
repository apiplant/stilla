import { render } from "@solidjs/web";
import "@stilla/ui";
import "./shell.css";
import { applyFilesTheme } from "./appearance";
import { restoreServers } from "./Servers";
import { App } from "./App";
import { SessionProvider } from "./session";

// Back from a sign-in provider: the session is in the cookie; the token
// apiplant also puts in the fragment is not needed, so it leaves the URL.
if (window.location.hash.startsWith("#token=")) history.replaceState(null, "", window.location.pathname + window.location.search);

restoreServers();
applyFilesTheme();

render(
  () => (
    <SessionProvider>
      <App />
    </SessionProvider>
  ),
  document.getElementById("root")!,
);
