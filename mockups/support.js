/*
 * Minimal local runtime for the Muse mockups.
 *
 * Each .dc.html file holds a template inside <x-dc> and a logic class in a
 * <script type="text/x-dc"> block. This file renders that template in the browser so
 * the screens work when opened straight from this folder, with no build step.
 *
 * Supported template features: {{ dotted.path }} holes in text and attributes,
 * <sc-for list as>, <sc-if value>, on* event attributes, and <helmet> for head content.
 */
(function () {
  'use strict';

  class DCLogic {
    constructor(props) {
      this.props = props || {};
      this.state = {};
    }
    setState(update) {
      Object.assign(this.state, typeof update === 'function' ? update(this.state) : update);
      if (this.__render) this.__render();
    }
    forceUpdate() {
      if (this.__render) this.__render();
    }
  }

  const WHOLE = /^\s*\{\{([^}]+)\}\}\s*$/;
  const HOLE = /\{\{([^}]+)\}\}/g;

  function lookup(path, scope) {
    path = path.trim();
    if (path === 'true') return true;
    if (path === 'false') return false;
    if (path === 'null') return null;
    if (path !== '' && !isNaN(path)) return Number(path);
    let value = scope;
    for (const key of path.split('.')) {
      if (value == null) return undefined;
      value = value[key];
    }
    return value;
  }

  function fill(text, scope) {
    return text.replace(HOLE, (_, path) => {
      const value = lookup(path, scope);
      return value == null ? '' : value;
    });
  }

  function attrPath(node, name) {
    return (node.getAttribute(name) || '').replace(/[{}]/g, '');
  }

  // Turn one template node into zero or more real DOM nodes, appended to `out`.
  function build(node, scope, out) {
    if (node.nodeType === 3) {
      if (!node.nodeValue.trim() && node.nodeValue.indexOf('\n') >= 0) return;
      out.push(document.createTextNode(fill(node.nodeValue, scope)));
      return;
    }
    if (node.nodeType !== 1) return;

    const tag = node.localName;
    if (tag === 'sc-for') {
      const list = lookup(attrPath(node, 'list'), scope) || [];
      const as = node.getAttribute('as') || 'item';
      list.forEach((item, index) => {
        const inner = Object.create(scope);
        inner[as] = item;
        inner.$index = index;
        node.childNodes.forEach((child) => build(child, inner, out));
      });
      return;
    }
    if (tag === 'sc-if') {
      if (lookup(attrPath(node, 'value'), scope)) node.childNodes.forEach((child) => build(child, scope, out));
      return;
    }

    const el = document.createElement(tag);
    el.__handlers = {};
    el.__props = {};
    for (const attr of Array.from(node.attributes)) {
      if (attr.name.startsWith('hint-')) continue;
      const whole = attr.value.match(WHOLE);
      if (whole && attr.name.startsWith('on')) {
        el.__handlers[attr.name.slice(2)] = lookup(whole[1], scope);
      } else if (whole) {
        const value = lookup(whole[1], scope);
        if (attr.name === 'checked' || attr.name === 'disabled') el.__props[attr.name] = !!value;
        else if (value != null && (value !== false || attr.name.startsWith('aria-'))) el.setAttribute(attr.name, String(value));
      } else {
        el.setAttribute(attr.name, fill(attr.value, scope));
      }
    }
    node.childNodes.forEach((child) => {
      const kids = [];
      build(child, scope, kids);
      kids.forEach((kid) => el.appendChild(kid));
    });
    out.push(el);
  }

  // Attach one delegating listener per event type, and apply DOM properties.
  function sync(el) {
    el.__listening = el.__listening || {};
    Object.keys(el.__handlers || {}).forEach((type) => {
      if (el.__listening[type]) return;
      el.__listening[type] = true;
      // Text fields report every keystroke, as the canvas runtime does.
      const typing = type === 'change' && el.matches('textarea, input:not([type=checkbox]):not([type=radio]):not([type=file])');
      el.addEventListener(typing ? 'input' : type, (event) => {
        const handler = el.__handlers && el.__handlers[type];
        if (typeof handler === 'function') handler(event);
      });
    });
    Object.keys(el.__props || {}).forEach((name) => {
      if (el[name] !== el.__props[name]) el[name] = el.__props[name];
    });
  }

  function adopt(node) {
    if (node.nodeType === 1) {
      sync(node);
      node.childNodes.forEach(adopt);
    }
    return node;
  }

  // Update `parent` in place to match `next`, so elements survive re-renders
  // (a click still lands even while playback is redrawing the screen).
  function morph(parent, next) {
    const old = Array.from(parent.childNodes);
    next.forEach((node, i) => {
      const current = old[i];
      if (!current) {
        parent.appendChild(adopt(node));
        return;
      }
      if (current.nodeType !== node.nodeType || current.localName !== node.localName) {
        parent.replaceChild(adopt(node), current);
        return;
      }
      if (node.nodeType === 3) {
        if (current.nodeValue !== node.nodeValue) current.nodeValue = node.nodeValue;
        return;
      }
      for (const attr of Array.from(current.attributes)) {
        if (!node.hasAttribute(attr.name)) current.removeAttribute(attr.name);
      }
      for (const attr of Array.from(node.attributes)) {
        if (current.getAttribute(attr.name) !== attr.value) current.setAttribute(attr.name, attr.value);
      }
      current.__handlers = node.__handlers;
      current.__props = node.__props;
      sync(current);
      morph(current, Array.from(node.childNodes));
    });
    for (let i = old.length - 1; i >= next.length; i--) parent.removeChild(old[i]);
  }

  function mount() {
    const host = document.querySelector('x-dc');
    const script = document.querySelector('script[data-dc-script]');
    if (!host || !script) return;

    const template = [];
    Array.from(host.childNodes).forEach((node) => {
      if (node.nodeType === 1 && node.localName === 'helmet') {
        Array.from(node.children).forEach((child) => document.head.appendChild(child));
      } else {
        template.push(node);
      }
    });
    host.textContent = '';
    host.style.display = 'block';

    const props = {};
    try {
      const declared = JSON.parse(script.getAttribute('data-props') || '{}');
      Object.keys(declared).forEach((key) => {
        if (key[0] !== '$' && declared[key] && 'default' in declared[key]) props[key] = declared[key].default;
      });
    } catch (error) {
      console.warn('Could not read data-props', error);
    }

    const Component = new Function('DCLogic', script.textContent + '\n;return Component;')(DCLogic);
    const component = new Component(props);

    const render = () => {
      const out = [];
      const scope = component.renderVals ? component.renderVals() : {};
      template.forEach((node) => build(node, scope, out));
      morph(host, out);
    };
    let queued = false;
    component.__render = () => {
      if (queued) return;
      queued = true;
      requestAnimationFrame(() => {
        queued = false;
        render();
      });
    };

    render();
    if (component.componentDidMount) component.componentDidMount();
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', mount);
  else mount();
})();
