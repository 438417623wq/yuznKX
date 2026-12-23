/*
 * RustTavern compatibility runtime — native bridge adapter.
 * Wraps the Android JavascriptInterface (__RustTavernNative) and exposes:
 *  - bridge.call(method, payload) synchronous
 *  - bridge.callAsync(method, payload) promise
 *  - event subscription for async native events (generation deltas etc.)
 */
(function () {
  'use strict';
  const native = window.__RustTavernNative || null;
  const listeners = new Map();

  function call(method, payload) {
    if (!native) throw new Error('RustTavern native bridge unavailable');
    const raw = native.call(method, JSON.stringify(payload || {}));
    let parsed;
    try { parsed = JSON.parse(raw); } catch (e) { throw new Error('bridge returned invalid JSON'); }
    if (!parsed.ok) {
      const msg = (parsed.error && parsed.error.message) || 'native call failed';
      const err = new Error(msg);
      err.code = parsed.error && parsed.error.code;
      throw err;
    }
    return parsed.data;
  }

  function callAsync(method, payload) {
    return new Promise((resolve, reject) => {
      setTimeout(() => {
        try { resolve(call(method, payload)); } catch (e) { reject(e); }
      }, 0);
    });
  }

  function log(level, message) {
    try { if (native) native.log(level, String(message)); } catch (_) {}
  }

  // Native pushes generation events here.
  window.__rtEvent = function (json) {
    let ev;
    try { ev = JSON.parse(json); } catch (_) { return; }
    const kind = ev.kind || ev.type || '';
    emit(kind, ev);
    if (ev.type && ev.type !== kind) emit(ev.type, ev);
    if (ev.requestId) emit('request:' + ev.requestId, ev);
  };

  function on(event, fn) {
    if (!listeners.has(event)) listeners.set(event, new Set());
    listeners.get(event).add(fn);
    return () => off(event, fn);
  }
  function off(event, fn) {
    const set = listeners.get(event);
    if (set) set.delete(fn);
  }
  function emit(event, data) {
    const set = listeners.get(event);
    if (!set) return;
    for (const fn of Array.from(set)) {
      try { fn(data); } catch (e) { log('error', 'listener error for ' + event + ': ' + (e && e.stack || e)); }
    }
  }

  window.RustTavernBridge = { call, callAsync, log, on, off, emit, isAvailable: !!native };
})();
