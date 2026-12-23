/*
 * RustTavern compatibility runtime — HTML message renderer with frontend-card iframes.
 * Messages containing HTML or frontend-card markup render in sandboxed iframes that
 * communicate through a postMessage bridge (tavernhelper-style iframe API).
 */
(function () {
  'use strict';
  const rt = () => window.RustTavernBridge;
  const state = () => window.RustTavernState;

  const messagesEl = () => document.getElementById('rt-messages');
  let renderedIds = new Map(); // messageId -> { el, iframes: [] }

  function hasHtml(mes) {
    return /<\/?[a-z][\s\S]*>/i.test(mes);
  }

  function looksLikeFile(mes) {
    const text = String(mes || '').toLowerCase();
    return text.includes('data-file') || text.includes('[file:') ||
      (text.includes('<a') && text.includes('download'));
  }

  function appendFileCard(host, mes) {
    const card = document.createElement('div');
    card.className = 'rt-file-card';
    const icon = document.createElement('div');
    icon.className = 'rt-file-icon';
    icon.textContent = '▣';
    const copy = document.createElement('div');
    copy.style.minWidth = '0';
    const name = document.createElement('strong');
    name.textContent = '聊天附件';
    const detail = document.createElement('small');
    detail.textContent = '在兼容前端中预览或下载';
    copy.appendChild(name);
    copy.appendChild(detail);
    card.appendChild(icon);
    card.appendChild(copy);
    host.appendChild(card);
  }

  function sanitize(text) {
    if (window.DOMPurify) return window.DOMPurify.sanitize(text, { ADD_TAGS: ['iframe', 'style', 'script'], ADD_ATTR: ['onclick', 'onchange', 'oninput'] });
    return text;
  }

  let iframeSeq = 0;

  /**
   * Builds a complete frontend-card HTML document.
   * The iframe exposes a TavernHelper-like message API via parent postMessage:
   *  - getChatMessages / setChatMessages / getVariables / setVariables
   *  - eventOn / eventEmit for host→iframe events
   *  - setHeight / setWidth for auto-resize
   */
  function buildCardDocument(mesHtml, messageId, messageIndex, cardStyles) {
    const baseStyle = cardStyles || '';
    const bridgeScript = `
<script>
(function () {
  const MSG_ID = ${JSON.stringify(messageId)};
  const MSG_INDEX = ${JSON.stringify(messageIndex)};
  window.__rtIframe = { messageId: MSG_ID, messageIndex: MSG_INDEX, pending: new Map(), seq: 0, listeners: new Map() };
  function callHost(method, payload) {
    return new Promise(function (resolve, reject) {
      const id = 'r' + (++window.__rtIframe.seq);
      window.__rtIframe.pending.set(id, { resolve: resolve, reject: reject });
      parent.postMessage({ __rt: 'call', id: id, method: method, payload: payload || {} }, '*');
    });
  }
  window.addEventListener('message', function (ev) {
    const d = ev.data;
    if (!d || !d.__rt) return;
    if (d.type === 'response') {
      const p = window.__rtIframe.pending.get(d.id);
      if (p) { window.__rtIframe.pending.delete(d.id); if (d.ok) p.resolve(d.data); else p.reject(new Error(d.error || 'host error')); }
    } else if (d.type === 'event') {
      const set = window.__rtIframe.listeners.get(d.event);
      if (set) set.forEach(function (fn) { try { fn(d.payload); } catch (e) { console.error(e); } });
    }
  });
  function notifyHeight() {
    try {
      const h = Math.max(document.documentElement.scrollHeight, document.body ? document.body.scrollHeight : 0, 80);
      parent.postMessage({ __rt: 'height', height: h, messageId: MSG_ID }, '*');
    } catch (e) {}
  }
  window.addEventListener('load', function () { notifyHeight(); setTimeout(notifyHeight, 50); setTimeout(notifyHeight, 250); });
  if (window.ResizeObserver) {
    try { new ResizeObserver(notifyHeight).observe(document.documentElement); } catch (e) {}
  }
  // TavernHelper-style API inside iframe.
  window.getChatMessages = function (range) {
    return callHost('getChatMessages', { range: range === undefined ? null : range });
  };
  window.setChatMessages = function (messages) { return callHost('setChatMessages', { messages: messages }); };
  window.createChatMessages = function (messages) { return callHost('createChatMessages', { messages: messages }); };
  window.deleteChatMessages = function (ids) { return callHost('deleteChatMessages', { ids: ids }); };
  window.getVariables = function (option) { return callHost('getVariables', option || {}); };
  window.setVariables = function (key, value, option) { return callHost('setVariables', { key: key, value: value, option: option || {} }); };
  window.replaceVariables = function (vars, option) { return callHost('replaceVariables', { variables: vars, option: option || {} }); };
  window.triggerSlash = function (cmd) { return callHost('triggerSlash', { command: cmd }); };
  window.eventOn = function (event, fn) {
    if (!window.__rtIframe.listeners.has(event)) window.__rtIframe.listeners.set(event, new Set());
    window.__rtIframe.listeners.get(event).add(fn);
    return { stop: function () { window.__rtIframe.listeners.get(event).delete(fn); } };
  };
  window.eventEmit = function (event, payload) { parent.postMessage({ __rt: 'event', event: event, payload: payload }, '*'); };
  window.getCurrentMessageId = function () { return MSG_ID; };
  window.getLastMessageId = function () { return MSG_ID; };
  window.setHeight = notifyHeight;
  window.openFloatingWindow = function (options) { return callHost('openFloatingWindow', options || {}); };
  window.closeFloatingWindow = function (id) { return callHost('closeFloatingWindow', { id: id }); };
  window.updateFloatingWindow = function (id, patch) { return callHost('updateFloatingWindow', { id: id, patch: patch || {} }); };
  window.SillyTavern = { getContext: function () { return { chat: [], events: [] }; } };
})();
<\/script>`;

    return `<!DOCTYPE html>
<html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<style>
html,body{margin:0;padding:0;background:transparent;color:#e6edf3;font-family:-apple-system,"Noto Sans CJK SC",sans-serif;font-size:14px;line-height:1.5;overflow:hidden;}
*{box-sizing:border-box;}
button{cursor:pointer;}
${baseStyle}
</style></head><body>${mesHtml}${bridgeScript}</body></html>`;
  }

  /** Renders a single message entry into the message list. */
  function renderMessage(stMessage, opts) {
    const container = messagesEl();
    if (!container) return;
    const msgId = stMessage.message_id || ('m_' + stMessage.index);
    const existing = renderedIds.get(msgId);
    if (existing) { existing.wrapper.remove(); renderedIds.delete(msgId); }

    const wrapper = document.createElement('div');
    wrapper.className = 'rt-msg ' + (stMessage.is_user ? 'rt-user' : stMessage.is_system ? 'rt-system' : 'rt-assistant');
    wrapper.dataset.messageId = msgId;

    const avatar = document.createElement('div');
    avatar.className = 'rt-msg-avatar';
    avatar.textContent = String(stMessage.is_user ? (stMessage.name || '你') : (stMessage.name || 'A')).trim().slice(0, 1) || '?';
    if (stMessage.is_user) avatar.style.background = 'linear-gradient(145deg,#33456f,#5469a6)';
    if (stMessage.is_system) avatar.style.background = 'linear-gradient(145deg,#0c9ba7,#35d0b4)';

    const main = document.createElement('div');
    main.className = 'rt-msg-main';
    const head = document.createElement('div');
    head.className = 'rt-msg-head';
    const name = document.createElement('strong');
    name.className = 'rt-msg-name';
    name.textContent = stMessage.is_system ? '系统' : (stMessage.name || (stMessage.is_user ? '你' : 'Assistant'));
    const role = document.createElement('span');
    role.className = 'rt-msg-role';
    role.textContent = stMessage.is_system ? 'system' : (stMessage.is_user ? 'user' : 'assistant');
    head.appendChild(name);
    head.appendChild(role);
    main.appendChild(head);

    const contentHost = document.createElement('div');
    contentHost.className = 'rt-msg-content';
    const mes = stMessage.mes || '';
    if (stMessage.is_user || !hasHtml(mes)) {
      contentHost.textContent = seExpand(mes);
      if (looksLikeFile(mes)) appendFileCard(contentHost, mes);
    } else {
      const cardHost = document.createElement('div');
      cardHost.className = 'rt-card';
      const iframe = document.createElement('iframe');
      iframe.setAttribute('sandbox', 'allow-scripts allow-same-origin allow-forms allow-modals allow-popups');
      iframe.setAttribute('allow', 'autoplay; encrypted-media');
      iframe.dataset.messageId = msgId;
      iframe.style.width = '100%';
      iframe.style.border = 'none';
      iframe.style.minHeight = '90px';
      iframe.srcdoc = buildCardDocument(sanitize(mes), msgId, stMessage.index, '');
      cardHost.appendChild(iframe);
      contentHost.appendChild(cardHost);
      if (looksLikeFile(mes)) appendFileCard(contentHost, mes);

      const record = { wrapper, iframe, msgId, index: stMessage.index };
      renderedIds.set(msgId, record);
      registerIframe(iframe, msgId, stMessage.index);
    }
    main.appendChild(contentHost);
    wrapper.appendChild(avatar);
    wrapper.appendChild(main);

    if (!renderedIds.has(msgId)) renderedIds.set(msgId, { wrapper, msgId, index: stMessage.index });
    container.appendChild(wrapper);

    if (window.RustTavernEvents) {
      if (stMessage.is_user) window.RustTavernEvents.emit('user_message_rendered', { messageId: msgId, index: stMessage.index });
      else window.RustTavernEvents.emit('character_message_rendered', { messageId: msgId, index: stMessage.index });
    }
  }

  function seExpand(text) {
    try { return window.RustTavernMacros ? window.RustTavernMacros.expand(text) : text; } catch (_) { return text; }
  }

  // ---------- Iframe postMessage protocol ----------
  const iframeMap = new Map(); // contentWindow -> { messageId, index }
  function registerIframe(iframe, messageId, index) {
    const key = () => iframeMap.get(iframe.contentWindow);
    // Attach map after load so contentWindow exists.
    const bind = () => { if (iframe.contentWindow) iframeMap.set(iframe.contentWindow, { messageId, index, iframe }); };
    iframe.addEventListener('load', bind);
    bind();
  }

  window.addEventListener('message', (ev) => {
    const d = ev.data;
    if (!d || !d.__rt) return;
    const meta = iframeMap.get(ev.source);
    if (!meta) return;
    const reply = (ok, data, error) => {
      try { ev.source.postMessage({ __rt: true, type: 'response', id: d.id, ok, data, error }, '*'); } catch (_) {}
    };
    try {
      if (d.type === 'height') {
        const h = Math.max(80, Math.min(2000, Number(d.height) || 80));
        if (meta.iframe) meta.iframe.style.height = h + 'px';
        return;
      }
      if (d.__rt !== 'call') return;
      switch (d.method) {
        case 'getChatMessages': return reply(true, window.TavernHelper.getChatMessages(d.payload.range == null ? undefined : d.payload.range));
        case 'setChatMessages': return reply(true, window.TavernHelper.setChatMessages(d.payload.messages || []));
        case 'createChatMessages': return reply(true, window.TavernHelper.createChatMessages(d.payload.messages || []));
        case 'deleteChatMessages': return reply(true, window.TavernHelper.deleteChatMessages(d.payload.ids || []));
        case 'getVariables': {
          const opt = d.payload.option || {};
          const result = {};
          if (opt.type === 'message') {
            const msg = state().messageById(meta.messageId);
            return reply(true, Object.assign({}, (msg && msg.variables) || {}));
          }
          const api = window.TavernHelper.getVariables(opt);
          return reply(true, api.list());
        }
        case 'setVariables': {
          const opt = d.payload.option || {};
          const key = d.payload.key;
          const value = d.payload.value;
          if (opt.type === 'message' || opt.type === 'floor') {
            window.TavernHelper.getFloorVariables().set(meta.messageId, key, value);
            state().invalidate();
            // Persist also directly into message variables.
          } else {
            const api = window.TavernHelper.getVariables(opt);
            api.set(key, value);
          }
          state().invalidate();
          return reply(true, true);
        }
        case 'replaceVariables': {
          const opt = d.payload.option || {};
          const vars = d.payload.variables || {};
          const keys = Object.keys(vars);
          if (opt.type === 'message' || opt.type === 'floor') {
            for (const k of keys) window.TavernHelper.getFloorVariables().set(meta.messageId, k, vars[k]);
          } else {
            const api = window.TavernHelper.getVariables(opt);
            for (const k of keys) api.set(k, vars[k]);
          }
          state().invalidate();
          return reply(true, true);
        }
        case 'triggerSlash': {
          Promise.resolve(window.RustTavernSTScript.execute(String(d.payload.command || ''), {})).then((r) => reply(true, r)).catch((e) => reply(false, null, e.message));
          return;
        }
        case 'openFloatingWindow': return reply(true, window.RustTavernFloating ? window.RustTavernFloating.open(d.payload || {}) : null);
        case 'closeFloatingWindow': return reply(true, window.RustTavernFloating ? window.RustTavernFloating.close(d.payload && d.payload.id) : false);
        case 'updateFloatingWindow': return reply(true, window.RustTavernFloating ? window.RustTavernFloating.update(d.payload && d.payload.id, d.payload && d.payload.patch) : false);
        case 'event': {
          if (window.RustTavernEvents) window.RustTavernEvents.emit('iframe_event', { event: d.event, payload: d.payload, messageId: meta.messageId });
          return;
        }
        default: return reply(false, null, 'unknown iframe method: ' + d.method);
      }
    } catch (e) {
      reply(false, null, e.message || String(e));
    }
  });

  // Broadcast host events to all iframes.
  function broadcastEvent(event, payload) {
    for (const [win, meta] of iframeMap.entries()) {
      try { win.postMessage({ __rt: true, type: 'event', event, payload }, '*'); } catch (_) {}
    }
  }

  function clear() {
    const container = messagesEl();
    if (container) container.innerHTML = '';
    renderedIds.clear();
    iframeMap.clear();
  }

  function renderAll(messages) {
    clear();
    const list = messages || state().messages();
    list.forEach((m) => renderMessage(m));
  }

  window.RustTavernRenderer = { renderMessage, renderAll, clear, seExpand, broadcastEvent };
})();
