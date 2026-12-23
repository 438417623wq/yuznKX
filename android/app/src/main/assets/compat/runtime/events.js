/*
 * RustTavern compatibility runtime — event bus with SillyTavern event_types.
 */
(function () {
  'use strict';

  const event_types = {
    APP_READY: 'app_ready',
    EXTRAS_CONNECTED: 'extras_connected',
    SETTINGS_UPDATED: 'settings_updated',
    SETTINGS_LOADED: 'settings_loaded',
    CHAT_CHANGED: 'chat_changed',
    CHAT_LOADED: 'chat_loaded',
    CHAT_CREATED: 'chat_created',
    CHAT_DELETED: 'chat_deleted',
    MESSAGE_SENT: 'message_sent',
    MESSAGE_RECEIVED: 'message_received',
    MESSAGE_EDITED: 'message_edited',
    MESSAGE_DELETED: 'message_deleted',
    MESSAGE_SWIPED: 'message_swiped',
    MESSAGE_UPDATED: 'message_updated',
    MESSAGE_SWIPE_DELETED: 'message_swipe_deleted',
    GENERATION_STARTED: 'generation_started',
    GENERATION_STOPPED: 'generation_stopped',
    GENERATION_ENDED: 'generation_ended',
    GENERATION_AFTER_COMMANDS: 'generation_after_commands',
    STREAM_TOKEN_RECEIVED: 'stream_token_received',
    CHARACTER_EDITED: 'character_edited',
    CHARACTER_DELETED: 'character_deleted',
    CHARACTER_DUPLICATED: 'character_duplicated',
    CHARACTER_IMPORTED: 'character_imported',
    CHARACTER_MESSAGE_RENDERED: 'character_message_rendered',
    USER_MESSAGE_RENDERED: 'user_message_rendered',
    WORLDINFO_UPDATED: 'worldinfo_updated',
    WORLDINFO_SETTINGS_UPDATED: 'worldinfo_settings_updated',
    PRESET_CHANGED: 'preset_changed',
    PRESET_IMPORTED: 'preset_imported',
    GROUP_CHAT_DELETED: 'group_chat_deleted',
    GROUP_CHAT_UPDATED: 'group_chat_updated',
    CHAT_BRANCH_CREATED: 'chat_branch_created',
    CHAT_BRANCH_SWITCHED: 'chat_branch_switched',
    CHAT_BRANCH_DELETED: 'chat_branch_deleted',
    EXTENSIONS_RELOADED: 'extensions_reloaded',
    ONLINE_STATUS_CHANGED: 'online_status_changed',
  };

  // Event names emitted by TavernHelper / scripts as well.
  const PREFIX_ALIASES = {
    'generation_started': 'generation_started',
    'generation_ended': 'generation_ended',
  };

  class EventBus {
    constructor() {
      this._map = new Map();
      this._history = [];
    }
    on(event, fn) {
      if (typeof fn !== 'function') throw new TypeError('listener must be a function');
      if (!this._map.has(event)) this._map.set(event, new Set());
      this._map.get(event).add(fn);
      const self = this;
      return {
        stop: () => self.off(event, fn),
        unsubscribe: () => self.off(event, fn),
        dispose: () => self.off(event, fn),
      };
    }
    once(event, fn) {
      const leaf = this.on(event, function (payload) {
        leaf.stop();
        fn(payload);
      });
      return leaf;
    }
    off(event, fn) {
      const set = this._map.get(event);
      if (set) set.delete(fn);
    }
    emit(event, payload) {
      const set = this._map.get(event);
      if (set) {
        for (const fn of Array.from(set)) {
          try { fn(payload); } catch (e) {
            window.RustTavernBridge && window.RustTavernBridge.log('error', 'event listener failed (' + event + '): ' + (e && e.stack || e));
          }
        }
      }
      window.RustTavernBridge && window.RustTavernBridge.emit(event, payload);
    }
    removeAll(event) {
      if (event === undefined) this._map.clear();
      else this._map.delete(event);
    }
    listenerCount(event) {
      const set = this._map.get(event);
      return set ? set.size : 0;
    }
  }

  const bus = new EventBus();

  // EventSource compatible facade used by SillyTavern.getContext().eventSource
  const eventSource = {
    event_types,
    on: (event, fn) => bus.on(event, fn),
    once: (event, fn) => bus.once(event, fn),
    off: (event, fn) => bus.off(event, fn),
    emit: (event, payload) => bus.emit(event, payload),
    removeListener: (event, fn) => bus.off(event, fn),
    removeAllListeners: (event) => bus.removeAll(event),
    listenerCount: (event) => bus.listenerCount(event),
  };

  window.RustTavernEvents = {
    bus,
    eventSource,
    event_types,
    on: (event, fn) => bus.on(event, fn),
    emit: (event, payload) => bus.emit(event, payload),
    off: (event, fn) => bus.off(event, fn),
  };
})();
