import { For, Show, createSignal } from "solid-js";
import { Icon } from "@stilla/ui";
import { filesTheme, filesThemes, saveFilesTheme } from "./appearance";

export function FilesAppearance() {
  const [selected, setSelected] = createSignal(filesTheme());
  return <section class="people-body personal-settings files-appearance" aria-labelledby="files-appearance-heading">
    <div class="settings-intro">
      <span class="settings-intro-icon"><Icon name="grid" size={21} /></span>
      <div>
        <h2 id="files-appearance-heading">Appearance</h2>
        <p>Personalize how the file browser looks on this device.</p>
      </div>
    </div>
    <div class="appearance-group-heading files-appearance-heading"><div><h3>Files theme</h3><p>Choose how the file browser looks on this device.</p></div></div>
    <div class="files-theme-grid" role="group" aria-labelledby="files-appearance-heading">
      <For each={filesThemes}>{(theme) => <button type="button" class="files-theme-card" aria-label={theme.label}
        aria-pressed={selected() === theme.id ? "true" : "false"} onClick={() => {
          saveFilesTheme(theme.id);
          setSelected(theme.id);
        }}>
        <span class="files-theme-preview" data-files-theme={theme.id} aria-hidden="true">
          <span class="files-theme-frame">
            <span class="files-theme-sidebar">
              <span class="files-theme-brand"><i /><b /></span>
              <span class="files-theme-nav"><Icon name="home" size={10} /><b /></span>
              <span class="files-theme-nav"><Icon name="clock" size={10} /><b /></span>
              <span class="files-theme-nav"><Icon name="star" size={10} /><b /></span>
            </span>
            <span class="files-theme-content">
              <span class="files-theme-toolbar"><strong>Files</strong><span>New</span></span>
              <span class="files-theme-row"><Icon name="folder" size={13} /><b>Projects</b><i /></span>
              <span class="files-theme-row"><Icon name="folder" size={13} /><b>Archive</b><i /></span>
              <span class="files-theme-row"><Icon name="file" size={13} /><b>Notes</b><i /></span>
            </span>
          </span>
        </span>
        <span class="files-theme-caption">
          <span><strong>{theme.label}</strong><small>{theme.detail}</small></span>
          <Show when={selected() === theme.id}><span class="files-theme-check" aria-hidden="true"><Icon name="check" size={13} /></span></Show>
        </span>
      </button>}</For>
    </div>
  </section>;
}
