/*
 * Two small helpers for building the screens without a framework.
 */

/**
 * Creates an element. `props` are attributes, except `class` (the class name) and names
 * starting with `on` (event listeners). Children may be elements or text.
 */
export function h(tag, props, ...children) {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(props || {})) {
    if (value == null || value === false) continue;
    if (name === 'class') element.className = value;
    else if (name.startsWith('on')) element.addEventListener(name.slice(2), value);
    else element.setAttribute(name, value === true ? '' : value);
  }
  element.append(...children.filter((child) => child != null && child !== false));
  return element;
}

/**
 * Makes a container's children match a list of items, reusing the elements already there.
 *
 * `create()` makes an empty element and `update(element, item, index)` fills it in. Elements
 * are reused in order, so a button keeps the keyboard focus when the list is redrawn after it
 * is pressed. The item is stored on the element as `element.item` for event listeners to read.
 */
export function syncList(container, items, create, update) {
  while (container.children.length > items.length) container.lastElementChild.remove();
  items.forEach((item, index) => {
    let element = container.children[index];
    if (!element) {
      element = create();
      container.append(element);
    }
    element.item = item;
    update(element, item, index);
  });
}
