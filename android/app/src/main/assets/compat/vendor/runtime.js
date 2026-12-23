/*
 * RustTavern compatibility runtime — vendor loader.
 * Exposes a lazy loader that injects script/style tags on demand and caches loaded modules.
 * Libraries are bundled locally under compat/vendor (no network required).
 */
(function () {
  'use strict';
  const VENDOR = {
    $: { js: 'vendor/jquery.min.js' },
    jQuery: { js: 'vendor/jquery.min.js' },
    _: { js: 'vendor/lodash.min.js' },
    Vue: { js: 'vendor/vue.global.prod.js' },
    Pinia: { js: 'vendor/pinia.iife.prod.js' },
    Zod: { js: 'vendor/zod.umd.js' },
    ejs: { js: 'vendor/ejs.min.js' },
    jsyaml: { js: 'vendor/js-yaml.min.js' },
    jsYaml: { js: 'vendor/js-yaml.min.js' },
    JsonPatch: { js: 'vendor/fast-json-patch.js' },
    DOMPurify: { js: 'vendor/purify.min.js' },
    toastr: { js: 'vendor/toastr.min.js', css: 'vendor/toastr.min.css' },
    fa: { css: 'vendor/fa/css/all.min.css' },
  };

  const loaded = new Map();
  const loading = new Map();
  const present = new WeakSet();

  function alreadyPresent(key) {
    switch (key) {
      case '$': case 'jQuery': return typeof window.jQuery !== 'undefined';
      case '_': return typeof window._ !== 'undefined';
      case 'Vue': return typeof window.Vue !== 'undefined';
      case 'Pinia': return typeof window.Pinia !== 'undefined';
      case 'Zod': return typeof window.zod !== 'undefined' || typeof window.Zod !== 'undefined';
      case 'ejs': return typeof window.ejs !== 'undefined';
      case 'jsyaml': case 'jsYaml': return typeof window.jsyaml !== 'undefined' || typeof window.jsYaml !== 'undefined';
      case 'JsonPatch': return typeof window.JsonPatch !== 'undefined';
      case 'DOMPurify': return typeof window.DOMPurify !== 'undefined';
      case 'toastr': return typeof window.toastr !== 'undefined';
      case 'fa': return true;
      default: return false;
    }
  }

  function injectCss(href) {
    if (document.querySelector(`link[data-rt-css="${href}"]`)) return;
    const link = document.createElement('link');
    link.rel = 'stylesheet';
    link.href = href;
    link.dataset.rtCss = href;
    document.head.appendChild(link);
  }

  function injectScript(src) {
    if (loaded.has(src)) return loaded.get(src);
    if (loading.has(src)) return loading.get(src);
    const p = new Promise((resolve, reject) => {
      const s = document.createElement('script');
      s.src = src;
      s.async = false;
      s.onload = () => { loaded.set(src, Promise.resolve()); resolve(); };
      s.onerror = () => { reject(new Error('failed to load ' + src)); };
      document.head.appendChild(s);
    });
    loading.set(src, p);
    return p;
  }

  /**
   * A synchronous-friendly getter: returns the global if already loaded, else the promise.
   * For synchronous script compatibility, call ensureSync first (uses async=false scripts),
   * and call ensureAsync for on-demand loading.
   */
  function ensure(key) {
    const entry = VENDOR[key];
    if (!entry) return Promise.reject(new Error('unknown vendor: ' + key));
    const jobs = [];
    if (entry.css) { injectCss(entry.css); }
    if (entry.js && !alreadyPresent(key)) jobs.push(injectScript(entry.js));
    return Promise.all(jobs).then(() => globalFor(key));
  }

  function globalFor(key) {
    switch (key) {
      case 'Zod': return window.zod || window.Zod;
      case 'jsyaml': case 'jsYaml': return window.jsyaml || window.jsYaml;
      default: return window[key];
    }
  }

  window.RustTavernVendor = {
    VENDOR,
    ensure,
    globalFor,
    ensureAll: (keys) => Promise.all(keys.map(ensure)),
  };
})();
