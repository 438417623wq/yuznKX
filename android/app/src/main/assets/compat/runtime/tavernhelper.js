/*
 * RustTavern compatibility runtime — TavernHelper API facade.
 * Synchronous APIs read from a scoped memory snapshot; mutations carry a version
 * and are validated by the Rust core.
 */
(function () {
  'use strict';
  const rt = () => window.RustTavernBridge;
  const state = () => window.RustTavernState;

  // ---- helper utilities ----
  function getChatMessages(range) {
    const all = state().messages();
    if (range === undefined || range === null) return all;
    if (typeof range === 'string') {
      // Lua-style ranges: "0-2", "-1", "last", "0-{{last}}"
      range = range.replace(/\{\{last\}\}/g, String(all.length - 1));
      if (range === 'last') return all.length ? [all[all.length - 1]] : [];
      const m = range.match(/^(-?\d+)\s*-\s*(-?\d+)$/);
      if (m) {
        const start = Number(m[1]); const end = Number(m[2]);
        return all.filter((_, i) => i >= start && i <= end);
      }
      const idx = Number(range);
      if (!Number.isNaN(idx)) return all[idx] ? [all[idx]] : [];
      return [];
    }
    if (Array.isArray(range)) {
      return range.map((r) => all[typeof r === 'number' ? r : Number(r)]).filter(Boolean);
    }
    return all;
  }

  function messageIndex(idOrObj) {
    const all = state().snapshot().messages || [];
    if (typeof idOrObj === 'number') return idOrObj;
    if (idOrObj && idOrObj.message_id) return all.findIndex((m) => m.id === idOrObj.message_id);
    if (idOrObj && idOrObj.messageId) return all.findIndex((m) => m.id === idOrObj.messageId);
    if (typeof idOrObj === 'string') return all.findIndex((m) => m.id === idOrObj);
    return -1;
  }

  function resolveMessage(idOrIndex) {
    const snap = state().snapshot();
    const arr = snap.messages || [];
    let idx = -1;
    if (typeof idOrIndex === 'number') idx = idOrIndex;
    else idx = arr.findIndex((m) => m.id === idOrIndex);
    if (idx < 0 || idx >= arr.length) return null;
    const m = state().toStMessage(arr[idx]);
    m.index = idx;
    return m;
  }

  // ---- messages ----
  function getChatMessagesAPI(...args) {
    return getChatMessages(args.length ? args[0] : undefined);
  }

  function createChatMessages(messages, options) {
    const results = [];
    for (const msg of (messages || [])) {
      if (!msg) continue;
      const payload = {
        role: msg.role || (msg.is_user ? 'user' : 'assistant'),
        content: msg.message || msg.content || msg.mes || '',
      };
      // Native core appends via generation placeholder; emulate by editing last placeholder when present.
      const res = rt().call('messages.create', payload);
      results.push(res);
    }
    state().invalidate();
    return results;
  }

  function setChatMessages(messages, options) {
    for (const item of (messages || [])) {
      if (!item) continue;
      const id = item.message_id || item.messageId || (item.message && (item.message.message_id || item.message.messageId));
      const content = item.message !== undefined ? item.message : (item.content !== undefined ? item.content : item.mes);
      const role = item.role || item.message?.role;
      if (id && content !== undefined) {
        rt().call('messages.edit', { id, content: String(content) });
      } else if (item.index !== undefined || item.message_index !== undefined) {
        const idx = item.message_index !== undefined ? item.message_index : item.index;
        const m = resolveMessage(idx);
        if (m && content !== undefined) rt().call('messages.edit', { id: m.message_id, content: String(content) });
      }
    }
    state().invalidate();
    return true;
  }

  function deleteChatMessages(idOrIndices, options) {
    const list = Array.isArray(idOrIndices) ? idOrIndices : [idOrIndices];
    for (const item of list) {
      const m = resolveMessage(item);
      if (m) rt().call('messages.delete', { id: m.message_id });
    }
    state().invalidate();
    return true;
  }

  // ---- variables ----
  function makeVarApi(scope, ownerId) {
    return {
      get: (key) => {
        const p = { scope, key };
        if (ownerId) p.ownerId = ownerId;
        return rt().call('variables.get', p).value;
      },
      set: (key, value) => {
        const p = { scope, key, value: value === undefined ? null : value };
        if (ownerId) p.ownerId = ownerId;
        rt().call('variables.set', p);
        return true;
      },
      delete: (key) => {
        const p = { scope, key };
        if (ownerId) p.ownerId = ownerId;
        rt().call('variables.delete', p);
        return true;
      },
      list: () => {
        const p = { scope };
        if (ownerId) p.ownerId = ownerId;
        return rt().call('variables.list', p);
      },
      updateWith: (key, updater) => {
        const cur = rt().call('variables.get', { scope, ownerId, key }).value;
        const next = typeof updater === 'function' ? updater(cur) : updater;
        rt().call('variables.set', { scope, key, value: next === undefined ? null : next, ownerId });
        return true;
      },
      replaceWith: (key, value) => {
        rt().call('variables.set', { scope, key, value, ownerId });
        return true;
      },
    };
  }

  const floorVarMemo = new Map();
  function floorVarApi() {
    return {
      get: (messageId, key) => rt().call('variables.get', { scope: 'floor', ownerId: messageId, key }).value,
      set: (messageId, key, value) => {
        rt().call('variables.set', { scope: 'floor', ownerId: messageId, key, value });
        return true;
      },
      delete: (messageId, key) => {
        rt().call('variables.delete', { scope: 'floor', ownerId: messageId, key });
        return true;
      },
      list: (messageId) => rt().call('variables.list', { scope: 'floor', ownerId: messageId }),
    };
  }

  // ---- generation ----
  function generate(config) {
    return new Promise((resolve, reject) => {
      try {
        const opts = config || {};
        const rid = 'th_' + Date.now() + '_' + Math.floor(Math.random() * 1e6);
        const off = window.RustTavernEvents.on('request:' + rid, (ev) => {
          if (ev.kind === 'done' || ev.kind === 'cancelled') {
            off(); state().invalidate(); resolve(ev.content || '');
          } else if (ev.kind === 'error') {
            off(); reject(new Error(ev.message || 'generate failed'));
          }
        });
        // Use ST generate path which handles request id alias.
        window.SillyTavern.getContext().generate('normal', opts).then(resolve).catch(reject);
      } catch (e) { reject(e); }
    });
  }

  function generateRaw(config) {
    const cfg = typeof config === 'string' ? { user_input: config } : (config || {});
    const prompt = cfg.user_input || cfg.prompt || '';
    const system = cfg.system_prompt || cfg.system || '';
    const connectionId = cfg.connection_id || '';
    return new Promise((resolve, reject) => {
      const rid = 'raw_' + Date.now() + '_' + Math.floor(Math.random() * 1e6);
      const off = window.RustTavernEvents.on('request:' + rid, (ev) => {
        if (ev.type === 'GENERATION_ENDED') {
          off();
          if (ev.success) resolve(ev.text || ''); else reject(new Error(ev.error || 'generateRaw failed'));
        }
      });
      try {
        rt().call('generateRaw', { prompt, system, connectionId, requestId: rid });
      } catch (e) { off(); reject(e); }
    });
  }

  function stopAllGeneration() {
    try { rt().call('messages.stopGeneration', {}); return true; } catch (_) { return false; }
  }

  // ---- worldbooks ----
  function listWorldbooks() { return rt().call('worldbooks.list', {}); }
  function getWorldbook(nameOrId) {
    const all = listWorldbooks();
    const found = all.find((w) => w.id === nameOrId || w.name === nameOrId);
    if (!found) throw new Error('worldbook not found: ' + nameOrId);
    return rt().call('worldbooks.get', { id: found.id });
  }
  function createWorldbook(worldbook, options) {
    const wb = Object.assign(
      { name: (options && options.worldbook_name) || (worldbook && worldbook.name) || ('世界书_' + Date.now()), description: '', entries: [] },
      worldbook || {},
    );
    const res = rt().call('worldbooks.save', { worldbook: wb });
    state().invalidate();
    return res;
  }
  function updateWorldbookWith(selector, updater, options) {
    const wb = getWorldbook(selector);
    const next = typeof updater === 'function' ? updater(wb) : Object.assign(wb, updater);
    const saved = rt().call('worldbooks.save', { worldbook: next || wb });
    state().invalidate();
    return saved;
  }
  function deleteWorldbook(selector) {
    const wb = getWorldbook(selector);
    rt().call('worldbooks.delete', { id: wb.id });
    state().invalidate();
    return true;
  }
  function getWorldbookNames() { return listWorldbooks().map((w) => w.name); }

  // ---- characters ----
  function getCharacters() { return rt().call('characters.list', {}); }
  function getCharacter(nameOrId) {
    const all = getCharacters();
    const found = all.find((c) => c.id === nameOrId || c.name === nameOrId);
    if (!found) throw new Error('character not found: ' + nameOrId);
    return rt().call('characters.get', { id: found.id });
  }
  function updateCharacterWith(selector, updater) {
    const c = getCharacter(selector);
    const next = typeof updater === 'function' ? updater(c) : Object.assign(c, updater);
    const saved = rt().call('characters.save', { character: next || c });
    state().invalidate();
    return saved;
  }
  function getCharacterNames() { return getCharacters().map((c) => c.name); }

  // ---- presets ----
  function getPresets() { return rt().call('presets.list', {}); }
  function getPreset(nameOrId) {
    const all = getPresets();
    const found = all.find((p) => p.id === nameOrId || p.name === nameOrId);
    if (!found) throw new Error('preset not found: ' + nameOrId);
    return rt().call('presets.get', { id: found.id });
  }
  function setPreset(nameOrId) { rt().call('presets.setActive', { id: nameOrId }); state().invalidate(); return true; }
  function getPresetNames() { return getPresets().map((p) => p.name); }

  // ---- regex ----
  function getRegexScripts() { return rt().call('regex.list', {}); }
  function setRegexScripts(scripts) {
    // Replace all by id: remove absent, upsert present.
    const existing = getRegexScripts();
    const keep = new Set((scripts || []).map((s) => s.id).filter(Boolean));
    for (const e of existing) if (!keep.has(e.id)) rt().call('regex.delete', { id: e.id });
    for (const s of (scripts || [])) rt().call('regex.save', { script: s });
    state().invalidate();
    return true;
  }
  function applyRegex(text, placement) {
    const res = rt().call('regex.apply', { text, placement: placement || 2 });
    if (res.needsJs && res.deferred && res.deferred.length) {
      // Execute JS-only regex expressions in the WebView engine.
      let out = res.text;
      for (const script of res.deferred) {
        const parsed = parseJsRegex(script.find_regex);
        if (!parsed) continue;
        out = out.replace(parsed.re, expandReplacement(script.replace_string, parsed.re.global, out));
      }
      return out;
    }
    return res.text;
  }

  function parseJsRegex(raw) {
    const s = String(raw || '').trim();
    if (s.startsWith('/')) {
      const last = s.lastIndexOf('/');
      if (last > 0) {
        const flags = s.slice(last + 1);
        try { return { re: new RegExp(s.slice(1, last), flags), global: flags.includes('g') }; } catch (_) { return null; }
      }
    }
    try { return { re: new RegExp(s), global: false }; } catch (_) { return null; }
  }
  function expandReplacement(template, global) {
    return function (...args) {
      let groups = args;
      if (typeof args[args.length - 1] === 'object') groups = args.slice(0, -1);
      const whole = groups[0]; const offset = groups[groups.length - 2]; const str = groups[groups.length - 1];
      return String(template)
        .replace(/\$\$/g, '\u0000')
        .replace(/\$&/g, whole)
        .replace(/\$`/g, str.slice(0, offset))
        .replace(/\$'/g, str.slice(offset + whole.length))
        .replace(/\$(\d+)/g, (m, n) => groups[Number(n)] !== undefined ? groups[Number(n)] : '')
        .replace(/\u0000/g, '$');
    };
  }

  // ---- events ----
  function eventOn(event, fn, option) {
    if (option && option.once) return window.RustTavernEvents.bus.once(event, fn);
    return window.RustTavernEvents.bus.on(event, fn);
  }
  function eventOnce(event, fn) { return window.RustTavernEvents.bus.once(event, fn); }
  function eventEmit(event, ...args) {
    // TavernHelper eventEmit forwards payload to listeners; emit on bus.
    const payload = args.length <= 1 ? args[0] : args;
    window.RustTavernEvents.bus.emit(event, payload);
  }
  function eventRemoveListener(event, fn) { window.RustTavernEvents.bus.off(event, fn); }

  // ---- prompt injection ----
  let injections = [];
  function injectPrompts(prompts, options) {
    for (const p of (prompts || [])) {
      const id = p.id || ('inj_' + Date.now() + '_' + Math.random().toString(36).slice(2, 8));
      const entry = {
        id,
        role: p.role || 'system',
        content: p.content || '',
        depth: p.depth === undefined || p.depth === null ? null : Number(p.depth),
        order: p.order || 100,
      };
      const idx = injections.findIndex((x) => x.id === id);
      if (idx >= 0) injections[idx] = entry; else injections.push(entry);
    }
    return true;
  }
  function uninjectPrompts(ids) {
    const list = Array.isArray(ids) ? ids : [ids];
    injections = injections.filter((x) => !list.includes(x.id));
    return true;
  }
  function getInjections() { return injections.slice(); }
  window.__rtInjections = () => injections.slice();

  // ---- slash commands ----
  function triggerSlash(command) {
    return Promise.resolve(window.RustTavernSTScript.execute(String(command || ''), {}));
  }
  function triggerSlashWith({ command, ...options }) {
    return Promise.resolve(window.RustTavernSTScript.execute(String(command || ''), options));
  }

  // ---- audio ----
  const audioRegistry = new Map();
  function playAudio(audioUrl, options) {
    const audio = new Audio(audioUrl);
    const key = (options && options.key) || audioUrl;
    audioRegistry.set(key, audio);
    audio.play().catch(() => {});
    return { stop: () => { audio.pause(); audio.currentTime = 0; } };
  }
  function pauseAudio(options) {
    const key = (options && options.key) || '';
    const a = audioRegistry.get(key);
    if (a) a.pause();
  }
  function resumeAudio(options) {
    const key = (options && options.key) || '';
    const a = audioRegistry.get(key);
    if (a) a.play().catch(() => {});
  }
  function stopAudio(options) {
    const key = options && options.key;
    if (key) { const a = audioRegistry.get(key); if (a) { a.pause(); a.currentTime = 0; } return; }
    for (const a of audioRegistry.values()) { a.pause(); a.currentTime = 0; }
  }
  function setAudioVolume(options) {
    const key = (options && options.key) || '';
    const a = audioRegistry.get(key) || [...audioRegistry.values()][0];
    if (a && options && options.volume !== undefined) a.volume = Math.max(0, Math.min(1, Number(options.volume)));
  }
  function getAudioList() { return [...audioRegistry.keys()]; }
  function isAudioPlaying(key) {
    const a = audioRegistry.get(key);
    return !!(a && !a.paused && !a.ended);
  }

  // ---- script buttons ----
  const buttons = new Map();
  function createScriptButtons(list) {
    const created = [];
    for (const b of (list || [])) {
      const btn = Object.assign({ id: b.id || ('btn_' + Date.now() + '_' + Math.random().toString(36).slice(2, 8)), name: b.name || '按钮', visible: b.visible !== false }, b);
      buttons.set(btn.id, btn);
      created.push(btn);
    }
    return created;
  }
  function getScriptButtons() { return [...buttons.values()]; }
  function setScriptButtons(list) { buttons.clear(); return createScriptButtons(list); }
  function triggerScriptButton(id) {
    const b = buttons.get(id);
    if (b && typeof b.onclick === 'function') b.onclick();
    return !!b;
  }

  // ---- frontend ----
  function getCurrentMessageId() {
    // Sets by renderer; defaults to last message.
    if (window.__rtCurrentMessageId !== undefined) return window.__rtCurrentMessageId;
    const arr = state().messages();
    return arr.length ? arr[arr.length - 1].message_id : '';
  }
  function formatAsTavernRegexedString(text, placement) {
    return applyRegex(String(text || ''), placement || 2);
  }

  const api = {
    // messages
    getChatMessages: getChatMessagesAPI,
    createChatMessages,
    setChatMessages,
    deleteChatMessages,
    getLastMessageId: () => {
      const arr = state().messages();
      return arr.length - 1;
    },
    getCurrentMessageId,
    // variables
    getVariables: (option) => makeVarApi((option && option.type) || 'chat', option && option.chat_id),
    replaceVariables: (variables, option) => {
      const api2 = makeVarApi((option && option.type) || 'chat', option && option.chat_id);
      for (const k of Object.keys(variables || {})) api2.set(k, variables[k]);
      return variables;
    },
    updateVariablesWith: (updater, option) => {
      const api2 = makeVarApi((option && option.type) || 'chat', option && option.chat_id);
      const current = api2.list();
      const next = typeof updater === 'function' ? updater(current) : updater;
      if (next && typeof next === 'object') for (const k of Object.keys(next)) api2.set(k, next[k]);
      return next;
    },
    getChatVariables: () => makeVarApi('chat'),
    getGlobalVariables: () => makeVarApi('global'),
    getCharacterVariables: () => makeVarApi('character'),
    getFloorVariables: floorVarApi,
    getBranchVariables: (option) => makeVarApi('branch', option && option.branch_id),
    // generation
    generate,
    generateRaw,
    stopAllGeneration: () => window.SillyTavern.getContext().executeSlashCommands('/stop'),
    // worldbooks
    getWorldbookNames,
    getWorldbook,
    createWorldbook,
    updateWorldbookWith,
    deleteWorldbook,
    getLorebookEntries: (wb) => (getWorldbook(wb).entries || []),
    // characters
    getCharacterNames,
    getCharacter,
    getCharacters,
    updateCharacterWith,
    // presets
    getPresetNames,
    getPreset,
    getPresets,
    setPreset,
    // regex
    getRegexScripts,
    setRegexScripts,
    formatAsTavernRegexedString,
    // events
    eventOn,
    eventOnce,
    eventEmit,
    eventRemoveListener,
    eventSource: window.RustTavernEvents.eventSource,
    event_types: window.RustTavernEvents.event_types,
    // prompts
    injectPrompts,
    uninjectPrompts,
    getInjections,
    // slash
    triggerSlash,
    triggerSlashWith,
    // audio
    playAudio, pauseAudio, resumeAudio, stopAudio, setAudioVolume, getAudioList, isAudioPlaying,
    // buttons
    createScriptButtons, getScriptButtons, setScriptButtons, triggerScriptButton,
    // frontend / runtime
    getCurrentChatId: () => state().sessionId(),
    getVariablesOption: () => ({}),
    tavern_events: window.RustTavernEvents.event_types,
  };

  window.TavernHelper = api;
  // Common aliases.
  window.TavernHelperAPI = api;
  window.getVariables = api.getVariables;
  window.replaceVariables = api.replaceVariables;
  window.updateVariablesWith = api.updateVariablesWith;
  window.eventOn = api.eventOn;
  window.eventOnce = api.eventOnce;
  window.eventEmit = api.eventEmit;
  window.eventRemoveListener = api.eventRemoveListener;
  window.eventSource = window.RustTavernEvents.eventSource;
  window.triggerSlash = api.triggerSlash;
  window.triggerSlashWith = api.triggerSlashWith;
  window.getChatMessages = api.getChatMessages;
  window.createChatMessages = api.createChatMessages;
  window.setChatMessages = api.setChatMessages;
  window.deleteChatMessages = api.deleteChatMessages;
  window.getLastMessageId = api.getLastMessageId;
  window.getCurrentMessageId = api.getCurrentMessageId;
})();
