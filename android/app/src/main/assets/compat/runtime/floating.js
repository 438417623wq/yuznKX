/* Compatibility-host floating window manager used by presets, scripts, and frontend cards. */
(function () {
  'use strict';

  let sequence = 0;
  const windows = new Map();

  function layer() {
    let root = document.getElementById('rt-float-layer');
    if (!root) {
      root = document.createElement('div');
      root.id = 'rt-float-layer';
      root.innerHTML = '<div class="rt-float-scrim" data-float-scrim></div><div class="rt-float-stack" data-float-stack></div>';
      document.body.appendChild(root);
      root.querySelector('[data-float-scrim]').addEventListener('click', function () {
        const active = Array.from(windows.values()).filter((item) => item.modal && item.closeOnBackdrop);
        active.forEach((item) => close(item.id));
      });
    }
    return root;
  }

  function safeText(value, fallback) {
    return value == null || value === '' ? fallback : String(value);
  }

  function applyModalState() {
    const root = layer();
    const modal = Array.from(windows.values()).some((item) => item.modal);
    root.classList.toggle('has-modal', modal);
  }

  function makeDraggable(handle, panel) {
    let startX = 0;
    let startY = 0;
    let originX = 0;
    let originY = 0;
    let dragging = false;

    handle.addEventListener('pointerdown', function (event) {
      if (event.target.closest('[data-float-close]')) return;
      dragging = true;
      handle.setPointerCapture(event.pointerId);
      const rect = panel.getBoundingClientRect();
      startX = event.clientX;
      startY = event.clientY;
      originX = rect.left;
      originY = rect.top;
      panel.style.left = originX + 'px';
      panel.style.top = originY + 'px';
      panel.style.right = 'auto';
      panel.style.bottom = 'auto';
    });

    handle.addEventListener('pointermove', function (event) {
      if (!dragging) return;
      const nextX = Math.max(8, Math.min(window.innerWidth - panel.offsetWidth - 8, originX + event.clientX - startX));
      const nextY = Math.max(8, Math.min(window.innerHeight - panel.offsetHeight - 8, originY + event.clientY - startY));
      panel.style.left = nextX + 'px';
      panel.style.top = nextY + 'px';
    });

    handle.addEventListener('pointerup', function () { dragging = false; });
    handle.addEventListener('pointercancel', function () { dragging = false; });
  }

  function renderContent(content, options) {
    const host = document.createElement('div');
    host.className = 'rt-float-content';
    if (options.url) {
      const iframe = document.createElement('iframe');
      iframe.className = 'rt-float-iframe';
      iframe.src = options.url;
      iframe.setAttribute('sandbox', 'allow-scripts allow-same-origin allow-forms allow-modals allow-popups');
      host.appendChild(iframe);
    } else if (options.html) {
      host.innerHTML = String(options.html);
    } else {
      host.textContent = safeText(options.text, '悬浮面板');
    }
    return host;
  }

  function open(rawOptions) {
    const options = Object.assign({
      id: '',
      title: '悬浮面板',
      html: '',
      text: '',
      url: '',
      width: 330,
      height: 420,
      modal: false,
      closeOnBackdrop: true,
      closeable: true,
      draggable: true,
    }, rawOptions || {});
    const id = safeText(options.id, 'float_' + (++sequence));
    const existing = windows.get(id);
    if (existing) {
      update(id, options);
      existing.panel.classList.add('is-pulsing');
      setTimeout(() => existing.panel.classList.remove('is-pulsing'), 260);
      return id;
    }

    const root = layer();
    const stack = root.querySelector('[data-float-stack]');
    const panel = document.createElement('section');
    panel.className = 'rt-float-window';
    panel.dataset.floatId = id;
    panel.style.width = Math.min(Number(options.width) || 330, window.innerWidth - 16) + 'px';
    panel.style.height = Math.min(Number(options.height) || 420, window.innerHeight - 24) + 'px';

    const header = document.createElement('header');
    header.className = 'rt-float-header';
    const title = document.createElement('strong');
    title.dataset.floatTitle = 'true';
    title.textContent = safeText(options.title, '悬浮面板');
    header.appendChild(title);
    if (options.closeable !== false) {
      const closeButton = document.createElement('button');
      closeButton.type = 'button';
      closeButton.className = 'rt-float-close';
      closeButton.dataset.floatClose = 'true';
      closeButton.setAttribute('aria-label', '关闭悬浮面板');
      closeButton.textContent = '×';
      closeButton.addEventListener('click', () => close(id));
      header.appendChild(closeButton);
    }
    panel.appendChild(header);
    panel.appendChild(renderContent(options.html || options.text, options));
    stack.appendChild(panel);

    const item = { id, panel, header, modal: !!options.modal, closeOnBackdrop: options.closeOnBackdrop !== false };
    windows.set(id, item);
    if (options.draggable !== false) makeDraggable(header, panel);
    applyModalState();
    requestAnimationFrame(() => panel.classList.add('is-open'));
    return id;
  }

  function update(id, patch) {
    const item = windows.get(String(id));
    if (!item) return false;
    const options = patch || {};
    if (options.title !== undefined) {
      const title = item.panel.querySelector('[data-float-title]');
      if (title) title.textContent = safeText(options.title, '悬浮面板');
    }
    if (options.width !== undefined) item.panel.style.width = Math.min(Number(options.width) || 330, window.innerWidth - 16) + 'px';
    if (options.height !== undefined) item.panel.style.height = Math.min(Number(options.height) || 420, window.innerHeight - 24) + 'px';
    if (options.html !== undefined || options.text !== undefined || options.url !== undefined) {
      const old = item.panel.querySelector('.rt-float-content');
      if (old) old.replaceWith(renderContent(options.html || options.text, options));
    }
    if (options.modal !== undefined) item.modal = !!options.modal;
    if (options.closeOnBackdrop !== undefined) item.closeOnBackdrop = options.closeOnBackdrop !== false;
    applyModalState();
    return true;
  }

  function close(id) {
    const item = windows.get(String(id));
    if (!item) return false;
    item.panel.classList.remove('is-open');
    setTimeout(() => {
      if (item.panel.parentNode) item.panel.parentNode.removeChild(item.panel);
      windows.delete(String(id));
      applyModalState();
    }, 180);
    return true;
  }

  function closeAll() {
    Array.from(windows.keys()).forEach(close);
  }

  window.RustTavernFloating = { open, update, close, closeAll, list: () => Array.from(windows.keys()) };
  window.openFloatingWindow = open;
  window.closeFloatingWindow = close;
  window.updateFloatingWindow = update;
})();
