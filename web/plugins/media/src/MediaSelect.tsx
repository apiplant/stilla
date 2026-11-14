import { For, createUniqueId } from "solid-js";
import { Icon } from "./Icon";

export function MediaSelect(props: {
  label: string;
  value: string;
  options: { value: string; label: string }[];
  onChange: (value: string) => void;
  class?: string;
}) {
  const id = createUniqueId();
  let trigger!: HTMLButtonElement;
  let panel!: HTMLDivElement;
  const position = () => {
    const rect = trigger.getBoundingClientRect();
    const width = Math.min(Math.max(rect.width, 180), window.innerWidth - 24);
    const top = rect.bottom + 6;
    const below = window.innerHeight - top - 12;
    const above = rect.top - 18;
    const opensUp = below < 180 && above > below;
    panel.style.width = width + "px";
    panel.style.left = Math.max(12, Math.min(rect.left, window.innerWidth - width - 12)) + "px";
    panel.style.top = opensUp ? "auto" : top + "px";
    panel.style.bottom = opensUp ? window.innerHeight - rect.top + 6 + "px" : "auto";
    panel.style.maxHeight = Math.min(300, opensUp ? above : below) + "px";
  };
  return <span class={["mc-select", props.class]}>
    <button class="mc-select-trigger" type="button" ref={trigger} popovertarget={id}
      aria-label={props.label + ": " + (props.options.find((option) => option.value === props.value)?.label ?? "")}
      onClick={position}>
      <span>{props.options.find((option) => option.value === props.value)?.label ?? props.label}</span>
      <span class="mc-select-chevron" aria-hidden="true" />
    </button>
    <div class="mc-select-options" id={id} popover="auto" ref={panel} role="group" aria-label={props.label}>
      <For each={props.options}>{(option) =>
        <button type="button" aria-pressed={option.value === props.value ? "true" : "false"} onClick={() => {
          panel.hidePopover();
          trigger.focus();
          props.onChange(option.value);
        }}><span>{option.label}</span>{option.value === props.value && <Icon name="check" size={14} />}</button>
      }</For>
    </div>
  </span>;
}
