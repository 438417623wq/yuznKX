/*
 * RustTavern compatibility runtime — script lifecycle manager.
 * Loads global, character, preset, message-frontend and background scripts with
 * isolated scopes, tracks resources, and unloads cleanly on character/session switch.
 */
(function () {
  'use strict';
  const rt = () => window.RustTavernBridge;
  const state = () => window.RustTavernState;

  let generation = 0; // increments on each load; older scripts become inert
  const loaded = [];

  function eventMetaSource() {
    return {
      character_id: state().characterId(),
      chat_id: state().sessionId(),
    };
  }

  /**
   * Creates a sandboxed script context. Scripts receive TavernHelper as global,
   * event helpers, jQuery if loaded, and register cleanup hooks.
   */
  function buildScope(meta, gen) {
    const cleanups = [];
    const scope = {
      __rt_meta: meta,
      __rt_alive: () => gen === generation,
      console: {
        log: (...a) => rt().log('info', '[' + meta.name + '] ' + a.map(String).join(' ')),
        warn: (...a) => rt().log('warn', '[' + meta.name + '] ' + a.map(String).join(' ')),
        error: (...a) => rt().log('error', '[' + meta.name + '] ' + a.map(String).join(' ')),
      },
      setTimeout: (fn, ms, ...args) => {
        const id = setTimeout(() => { if (gen === generation) fn(...args); }, ms);
        cleanups.push(() => clearTimeout(id));
        return id;
      },
      setInterval: (fn, ms, ...args) => {
        const id = setInterval(() => { if (gen === generation) fn(...args); }, ms);
        cleanups.push(() => clearInterval(id));
        return id;
      },
      clearTimeout,
      clearInterval,
      addEventListener: (...args) => {
        window.addEventListener(...args);
        cleanups.push(() => window.removeEventListener(...args));
      },
      onCleanup: (fn) => { if (typeof fn === 'function') cleanups.push(fn); },
      // API surfaces
      TavernHelper: window.TavernHelper,
      TavernUI: window.RustTavernFloating,
      openFloatingWindow: window.openFloatingWindow,
      closeFloatingWindow: window.closeFloatingWindow,
      updateFloatingWindow: window.updateFloatingWindow,
      getVariables: window.getVariables,
      replaceVariables: window.replaceVariables,
      updateVariablesWith: window.updateVariablesWith,
      eventOn: (event, fn, opt) => {
        const sub = window.TavernHelper.eventOn(event, (ayer) => { if (gen === generation) fn(ayer); }, opt);
        if (sub && sub.stop) cleanups.push(() => sub.stop());
        return sub;
      },
      eventOnce: window.eventOnce,
      eventEmit: window.eventEmit,
      eventRemoveListener: window.eventRemoveListener,
      eventSource: window.eventSource,
      event_types: window.event_types,
      triggerSlash: window.triggerSlash,
      triggerSlashWith: window.triggerSlashWith,
      SillyTavern: window.SillyTavern,
      jQuery: window.jQuery,
      $: window.jQuery,
      _: window._,
      getChatMessages: window.getChatMessages,
      createChatMessages: window.createChatMessages,
      setChatMessages: window.setChatMessages,
      deleteChatMessages: window.deleteChatMessages,
      formatAsTavernRegexedString: window.TavernHelper.formatAsTavernRegexedString,
      getLastMessageId: window.getLastMessageId,
      getCurrentMessageId: window.getCurrentMessageId,
      console_log: (...a) => rt().log('info', a.map(String).join(' ')),
    };
    return { scope, cleanups };
  }

  function runScript(source, meta, gen) {
    const { scope, cleanups } = buildScope(meta, gen);
    const names = Object.keys(scope);
    const values = names.map((n) => scope[n]);
    try {
      // Scripts may use top-level await? We keep function form for compatibility.
      const fn = new Function(...names, '"use strict";\n' + source);
      const result = fn(...values);
      if (result && typeof result.then === 'function') {
        result.catch((e) => rt().log('error', '[' + meta.name + '] async error: ' + (e && e.stack || e)));
      }
      loaded.push({ meta, cleanups });
      rt().log('info', 'loaded script: ' + meta.name + ' (' + meta.type + ')');
      return true;
    } catch (e) {
      rt().log('error', 'script failed: ' + meta.name + ' — ' + (e && e.stack || e));
      return false;
    }
  }

  function collectScripts() {
    const snap = state().snapshot();
    const out = [];
    // 1. Global scripts from settings extras.
    const settingsExtra = (snap.settings && snap.settings.extra) || {};
    const globalScripts = settingsExtra.tavern_scripts || settingsExtra.scripts || [];
    if (Array.isArray(globalScripts)) {
      for (const s of globalScripts) {
        if (s && s.enabled !== false && s.content) {
          out.push({ name: s.name || s.id || 'global', content: s.content, type: 'global', id: s.id });
        }
      }
    }
    // 2. Character scripts from the active character's extensions.
    if (snap.ownerCharacterId) {
      try {
        const character = rt().call('characters.get', { id: snap.ownerCharacterId });
        const ext = character.extensions || {};
        const candidates = [];
        for (const key of ['tavern_helper', 'TavernHelper', 'scripts', 'card_scripts']) {
          const v = ext[key];
          if (Array.isArray(v)) candidates.push(...v);
          else if (v && Array.isArray(v.scripts)) candidates.push(...v.scripts);
        }
        if (Array.isArray(character.scripts)) candidates.push(...character.scripts);
        for (const s of candidates) {
          if (s && (s.enabled === true || s.enabled === undefined) && (s.content || s.script || s.code)) {
            out.push({
              name: s.name || s.id || 'character',
              content: s.content || s.script || s.code,
              type: 'character',
              id: s.id,
              info: s.info,
            });
          }
        }
        // 3. Message-frontend scripts declared in extensions (regex-based rendering scripts).
        const fe = ext.frontend_scripts || ext.message_scripts || [];
        if (Array.isArray(fe)) {
          for (const s of fe) {
            if (s && s.enabled !== false && s.content) {
              out.push({ name: s.name || 'frontend', content: s.content, type: 'frontend', id: s.id });
            }
          }
        }
      } catch (e) {
        rt().log('warn', 'character script collection failed: ' + e.message);
      }
    }
    return out;
  }

  function unloadAll() {
    generation++;
    for (const item of loaded.splice(0)) {
      try { (item.meta.cleanups || []).forEach((fn) => fn()); } catch (_) {}
      for (const fn of item.cleanups.splice(0)) {
        try { fn(); } catch (_) {}
      }
    }
    window.TavernHelper.uninjectPrompts(window.TavernHelper.getInjections().map((i) => i.id));
    window.RustTavernEvents.bus.removeAll();
    // Re-attach core UI listeners after removal by re-emitting a reload hook.
    window.RustTavernEvents.emit('extensions_reloaded');
  }

  function loadAll() {
    // Check per-script enabled state stored in settings.extra.script_toggles.
    unloadAll();
    const scripts = collectScripts();
    const gen = generation;
    for (const s of scripts) {
      if (s.type === 'frontend') {
        // Frontend scripts execute inside message iframes (see renderer), not host.
        continue;
      }
      runScript(s.content, { name: s.name, type: s.type, id: s.id, info: s.info }, gen);
    }
    return scripts.length;
  }

  window.RustTavernScripts = {
    loadAll,
    unloadAll,
    collectScripts,
    get loadedCount() { return loaded.length; },
  };
})();
