import { Show, createSignal, onSettled } from "solid-js";
import { ApiError } from "@stilla/sdk";
import { Button } from "@stilla/ui";
import { Folder } from "./Folder";
import type { InspectorTab } from "./files/Inspector";
import { joinPath, nameOf } from "./format";
import { useSession } from "./session";

type Draft = { trigger: "manual" | "schedule"; time: string; action: string };

export function Flow(props: { path: string; onInspect: (path: string, tab: InspectorTab) => void }) {
  const { client } = useSession();
  const [draft, setDraft] = createSignal<Draft>({ trigger: "manual", time: "09:00", action: "" });
  const [ready, setReady] = createSignal(false);
  const [writable, setWritable] = createSignal(false);
  const [saving, setSaving] = createSignal(false);
  const [status, setStatus] = createSignal("");
  const config = () => joinPath(props.path, "automation.json");
  onSettled(() => {
    void client.json<{ access: string }>("/api/access?path=" + encodeURIComponent(props.path))
      .then((access) => setWritable(access.access === "write"), () => {});
    void client.read(config()).then((response) => response.json()).then((saved: Draft) => {
      setDraft({
        trigger: saved.trigger === "schedule" ? "schedule" : "manual",
        time: typeof saved.time === "string" ? saved.time : "09:00",
        action: typeof saved.action === "string" ? saved.action : "",
      });
      setReady(true);
    }).catch((err) => {
      if (err instanceof ApiError && err.status === 404) setReady(true);
      else setStatus("Could not read the automation draft.");
    });
  });
  const save = async (event: SubmitEvent) => {
    event.preventDefault();
    if (!ready() || !writable() || saving()) return;
    setSaving(true);
    try {
      await client.write(config(), JSON.stringify(draft(), null, 2) + "\n");
      setStatus("Draft saved");
    } catch (err) {
      setStatus(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };
  return <>
    <section class="flow-config">
      <h1>{nameOf(props.path).replace(/\.flow$/i, "")}</h1>
      <p class="muted">Automation draft. Running and scheduling are not implemented yet.</p>
      <form onSubmit={save}>
        <fieldset disabled={!ready() || !writable() || saving()}>
          <legend>Trigger</legend>
          <label><input type="radio" name="trigger" checked={draft().trigger === "manual"} onChange={() => setDraft({ ...draft(), trigger: "manual" })} /> Run manually</label>
          <label><input type="radio" name="trigger" checked={draft().trigger === "schedule"} onChange={() => setDraft({ ...draft(), trigger: "schedule" })} /> Schedule by time</label>
          <Show when={draft().trigger === "schedule"}><label>Daily at <input class="ui-input" type="time" required value={draft().time} onInput={(event) => setDraft({ ...draft(), time: event.currentTarget.value })} /></label></Show>
          <label class="flow-action">What should it do?
            <textarea class="ui-input" rows={3} value={draft().action} onInput={(event) => setDraft({ ...draft(), action: event.currentTarget.value })} />
          </label>
          <Button type="submit" variant="primary">Save draft</Button>
        </fieldset>
        <Show when={status()}><p role="status">{status()}</p></Show>
      </form>
    </section>
    <Folder path={props.path} onInspect={props.onInspect} />
  </>;
}
