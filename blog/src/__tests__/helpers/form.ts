import { DOMWrapper, type VueWrapper } from "@vue/test-utils";

const CONTROLS = "input, textarea, select";

function labelByText(wrapper: VueWrapper, text: string) {
  const label = wrapper
    .findAll("label")
    .find((candidate) => candidate.text().trim().startsWith(text));
  if (!label) throw new Error(`no label starting with "${text}"`);
  return label;
}

/** Follows the label's `for` attribute, else looks inside a wrapping label. */
export function controlByLabel(wrapper: VueWrapper, text: string) {
  const label = labelByText(wrapper, text);
  const id = label.attributes("for");
  return id ? wrapper.get(`[id="${id}"]`) : label.get(CONTROLS);
}

/** The `.field` container of a label, or the label itself when it wraps all. */
export function fieldByLabel(wrapper: VueWrapper, text: string) {
  const label = labelByText(wrapper, text);
  return new DOMWrapper(label.element.closest(".field") ?? label.element);
}
