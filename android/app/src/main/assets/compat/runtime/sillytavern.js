/*
 * RustTavern compatibility runtime — SillyTavern API facade.
 * Implements SillyTavern.getContext() backed by real project data and the Rust core.
 */
(function () {
  'use strict';
  const rt = () => window.RustTavernBridge;
  const state = () => window.RustTavernState;
  const bus = () => window.RustTavernEvents;

  let contextVersion = 0;

  function myChars() {
    try { return rt().call('characters.list', {}) || []; } catch (_) { return []; }
  }

  function personaName() {
    const snap = state().snapshot();
    return (snap.persona && snap.persona.name) || (snap.settings && snap.settings.user_name) || 'User';
  }

  function buildContext() {
    const snap = state().snapshot();
    const chars = myChars();
    const rawSession = snap.session;
    const messages = state().messages();
    const characterId = rawSession ? chars.findIndex((c) => c.id === rawSession.character_id) : 0;
    const char = characterId >= 0 ? chars[characterId] : (chars[0] || {});
    const chat = messages.map((m, i) => {
      m.index = i;
      return m;
    });
    const settings = snap.settings || {};
    return {
      chat,
      characters: chars.map((c) => ({
        name: c.name, avatar: c.id, description: c.description, personality: c.personality,
        scenario: c.scenario, first_mes: c.first_mes, mes_example: c.mes_example,
        character_id: c.id, data: c, tags: c.tags || [], alternate_greetings: c.alternate_greetings || [],
      })),
      characterId: characterId >= 0 ? characterId : 0,
      characterId0: characterId >= 0 ? characterId : 0,
      chatId: rawSession ? rawSession.id : '',
      chatMetadata: Object.assign({}, snap.chatMetadata || {}),
      extensionSettings: Object.assign({}, settings.extra || {}, { __rt_settings: settings }),
      powerUserSettings: Object.assign({}, settings.extra || {}, { __rt_settings: settings }),
      eventSource: bus().eventSource,
      eventTypes: bus().event_types,
      name1: personaName(),
      name2: (char && char.name) || 'Assistant',
      model: (snap.activeConnection && snap.activeConnection.model) || '',
      characters: chars.map((c) => ({
        name: c.name, avatar: c.id, description: c.description, personality: c.personality,
        scenario: c.scenario, first_mes: c.first_mes, mes_example: c.mes_example,
        character_id: c.id, data: c, tags: c.tags || [], alternate_greetings: c.alternate_greetings || [],
      })),
      maxContext: 8192,
      onlineStatus: 'online',
      groups: [],
      getCharacters: () => myChars(),
      setCharacterId: (id) => { contextVersion = id; },
      getRequestHeaders: () => ({}),
      substituteParams: (text) => window.RustTavernMacros.expand(text),
      substituteParamsExtended: (text, extra) => window.RustTavernMacros.expand(text, extra),
      generate: (type, options) => generateCompat(type, options),
      generateQuietPrompt: (payload) => generateQuietPrompt(payload),
      generateRaw: (options) => generateRawCompat(options),
      saveChat: () => { state().invalidate(); return Promise.resolve(true); },
      saveMetadata: () => saveMetadata(),
      saveSettingsDebounced: () => saveExtensionSettingsDebounced(),
      executeSlashCommandsWithOptions: (text, options) => executeSlashCommands(text, options),
      executeSlashCommands: (text) => executeSlashCommands(text, {}),
      reloadChat: (chatId) => reloadChat(chatId),
      sendSystemMessage: (text, type) => {
        bus().emit(bus().event_types.MESSAGE_RECEIVED, { message: text, type: type || 'system' });
        return true;
      },
      addOneMessage: (mes) => { bus().emit('rt_add_message', mes); return true; },
      saveChatConditional: () => Promise.resolve(true),
      Chat: messages,
      chat_metadata: Object.assign({}, snap.chatMetadata || {}),
      character: char,
      chatIdString: rawSession ? rawSession.id : '',
      getCurrentChatId: () => rawSession ? rawSession.id : '',
      getCharacterId: () => characterId,
      getLastMessageId: () => chat.length - 1,
      getMessageById: (id) => {
        const arr = snap.messages || [];
        const idx = arr.findIndex((m) => m.id === id);
        if (idx < 0) return null;
        const m = state().toStMessage(arr[idx]);
        m.index = idx;
        return m;
      },
      getChat: () => chat,
      getCharacters: () => myChars(),
    };
  }

  function saveMetadata() {
    const ctx = buildContext();
    try {
      rt().call('variables.set', { scope: 'meta', key: 'chat_metadata', value: ctx.chatMetadata });
      state().invalidate();
      return Promise.resolve(true);
    } catch (e) {
      return Promise.reject(e);
    }
  }

  function saveExtensionSettingsDebounced() {
    try {
      const ctx = buildContext();
      const merged = Object.assign({}, ctx.extensionSettings);
      // Omit internal helper field.
      const out = {};
      for (const k of Object.keys(merged)) if (k !== '__rt_settings') out[k] = merged[k];
      const settings = Object.assign({}, ctx.extensionSettings.__rt_settings || {}, { extra: out });
      rt().call('settings.save', { settings });
      bus().emit(bus().event_types.SETTINGS_UPDATED);
      return Promise.resolve(true);
    } catch (e) {
      return Promise.reject(e);
    }
  }

  function reloadChat(chatId) {
    state().invalidate();
    bus().emit(bus().event_types.CHAT_CHANGED, chatId || '');
    return Promise.resolve(true);
  }

  function generateCompat(type, options) {
    return new Promise((resolve, reject) => {
      try {
        const opts = Object.assign({}, options || {});
        const payload = {
          user_text: opts.user_input || null,
          regenerate_message_id: opts.regenerate_message_id || null,
          swipe_message_id: opts.swipe_message_id || null,
          continue_from_history: opts.user_input ? false : true,
          connection_id: opts.connection_id || '',
        };
        const requestId = 'st_' + Date.now() + '_' + Math.floor(Math.random() * 1e6);
        payload.requestId = requestId;
        bus().emit(bus().event_types.GENERATION_STARTED, { type: type || 'normal', options: opts });
        let full = '';
        const off = bus().on('request:' + requestId, (ev) => {
          const kind = ev.kind || ev.type;
          if (kind === 'delta') {
            full += ev.delta || '';
            bus().emit(bus().event_types.STREAM_TOKEN_RECEIVED, ev.delta || '');
            if (opts.stream_callback) opts.stream_callback(full);
          } else if (kind === 'done' || kind === 'cancelled') {
            off();
            if (kind === 'cancelled') bus().emit(bus().event_types.GENERATION_STOPPED);
            bus().emit(bus().event_types.GENERATION_ENDED, { content: ev.content || full });
            state().invalidate();
            resolve({ text: ev.content || full, content: ev.content || full, finish_reason: ev.finishReason || 'stop' });
          } else if (kind === 'error') {
            off();
            reject(new Error(ev.message || 'generation failed'));
          }
        });
        const started = rt().call('generate', payload);
        // Track native request id alias.
        if (started && started.requestId && started.requestId !== requestId) {
          const offNative = bus().on('request:' + started.requestId, (ev) => {
            const kind = ev.kind || ev.type;
            if (kind === 'delta') {
              full += ev.delta || '';
              bus().emit(bus().event_types.STREAM_TOKEN_RECEIVED, ev.delta || '');
              if (opts.stream_callback) opts.stream_callback(full);
            } else if (kind === 'done' || kind === 'cancelled') {
              offNative(); off();
              state().invalidate();
              resolve({ text: ev.content || full, content: ev.content || full });
            } else if (kind === 'error') {
              offNative(); off();
              reject(new Error(ev.message || 'generation failed'));
            }
          });
        }
      } catch (e) { reject(e); }
    });
  }

  function generateQuietPrompt(payload) {
    return new Promise((resolve, reject) => {
      try {
        const rid = 'quiet_' + Date.now();
        const off = bus().on('request:' + rid, (ev) => {
          if (ev.type === 'GENERATION_ENDED') {
            off();
            if (ev.success) resolve(ev.text || ''); else reject(new Error(ev.error || 'quiet generation failed'));
          }
        });
        rt().call('generateRaw', { prompt: typeof payload === 'string' ? payload : payload.prompt, system: payload.system || '', requestId: rid });
      } catch (e) { reject(e); }
    });
  }

  function generateRawCompat(options) {
    if (typeof options === 'string') return generateQuietPrompt({ prompt: options });
    return generateQuietPrompt(options || {});
  }

  function executeSlashCommands(text, options) {
    try {
      const result = window.RustTavernSTScript.execute(text, options || {});
      return Promise.resolve(result);
    } catch (e) {
      return Promise.reject(e);
    }
  }

  window.SillyTavern = {
    getContext: () => buildContext(),
    get characters() { return myChars(); },
    eventSource: bus().eventSource,
    eventTypes: bus().event_types,
    getContextVersion: () => contextVersion,
  };
})();
