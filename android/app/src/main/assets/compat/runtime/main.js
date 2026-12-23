/*
 * RustTavern compatibility runtime — host page bootstrap.
 * Initializes state, renders messages, loads scripts, and drives generation from the UI.
 */
(function () {
  'use strict';
  const rt = () => window.RustTavernBridge;
  const state = () => window.RustTavernState;
  const bus = () => window.RustTavernEvents;

  const statusEl = () => document.getElementById('rt-status');
  const inputEl = () => document.getElementById('rt-input');
  const sendBtn = () => document.getElementById('rt-send');

  let generating = false;
  let activeRequestId = null;
  let activeMessageId = null;

  function setStatus(text) { const el = statusEl(); if (el) el.textContent = text; }

  function updateHeader() {
    const nameEl = document.getElementById('rt-topbar-name');
    const sessionEl = document.getElementById('rt-topbar-session');
    const avatarEl = document.getElementById('rt-topbar-avatar');
    const characterName = state().characterName ? state().characterName() : 'RustTavern';
    const session = state().session ? state().session() : null;
    if (nameEl) nameEl.textContent = characterName || 'RustTavern';
    if (sessionEl) sessionEl.textContent = (session && (session.title || session.name)) || '兼容前端 · 当前会话';
    if (avatarEl) avatarEl.textContent = String(characterName || 'R').slice(0, 1);
  }

  function scrollToBottom() {
    const el = document.getElementById('rt-messages');
    if (el) el.scrollTop = el.scrollHeight;
  }

  function refreshAndRender() {
    state().invalidate();
    state().snapshot();
    updateHeader();
    window.RustTavernRenderer.renderAll(state().messages());
    scrollToBottom();
  }

  function loadScriptsAndNotify() {
    try {
      const n = window.RustTavernScripts.loadAll();
      setStatus('兼容宿主就绪 · 已加载 ' + n + ' 个脚本');
    } catch (e) {
      setStatus('脚本加载出错: ' + e.message);
    }
    bus().emit(bus().event_types.APP_READY);
    bus().emit(bus().event_types.CHAT_CHANGED, state().sessionId());
  }

  function onEvent(event) {
    const kind = event.kind || event.type;
    if (kind === 'start') {
      activeMessageId = event.messageId;
      activeRequestId = event.requestId;
      generating = true;
      updateSendButton();
      setStatus('正在生成…');
    } else if (kind === 'delta') {
      // Streaming updates are throttled by native; re-render the active message only.
      const msg = state().messageById(event.messageId || activeMessageId);
      if (msg) {
        msg.content = (msg.content || '') + (event.delta || '');
        const updated = state().toStMessage(msg);
        window.RustTavernRenderer.renderMessage(updated);
        scrollToBottom();
      }
      bus().emit(bus().event_types.STREAM_TOKEN_RECEIVED, event.delta || '');
    } else if (kind === 'done' || kind === 'cancelled') {
      generating = false;
      activeRequestId = null;
      activeMessageId = null;
      updateSendButton();
      refreshAndRender();
      setStatus(kind === 'cancelled' ? '已停止生成' : '就绪');
      bus().emit(kind === 'cancelled' ? bus().event_types.GENERATION_STOPPED : bus().event_types.GENERATION_ENDED, { content: event.content || '' });
    } else if (kind === 'error') {
      generating = false;
      activeRequestId = null; activeMessageId = null;
      updateSendButton();
      refreshAndRender();
      setStatus('生成失败: ' + (event.message || 'unknown error'));
      bus().emit('generation_error', event);
    }
  }

  // Native events routed by bridge.js into window.RustTavernEvents.
  window.RustTavernBridge.on('start', onEvent);
  window.RustTavernBridge.on('delta', onEvent);
  window.RustTavernBridge.on('done', onEvent);
  window.RustTavernBridge.on('cancelled', onEvent);
  window.RustTavernBridge.on('error', onEvent);

  function updateSendButton() {
    const btn = sendBtn();
    if (!btn) return;
    btn.textContent = generating ? '停止' : '发送';
    btn.classList.toggle('stop', generating);
  }

  function send() {
    if (generating) {
      try { rt().call('generate.cancel', { requestId: activeRequestId || '' }); } catch (_) {}
      return;
    }
    const input = inputEl();
    if (!input) return;
    const text = input.value.trim();
    if (!text) return;
    input.value = '';
    bus().emit(bus().event_types.MESSAGE_SENT, { message: text });
    try {
      const started = rt().call('generate', {
        user_text: text,
        continue_from_history: false,
      });
      activeRequestId = started.requestId;
      activeMessageId = started.messageId;
      generating = true;
      updateSendButton();
      // Render optimistic user message immediately.
      state().invalidate();
      const list = state().messages();
      window.RustTavernRenderer.renderAll(list);
      scrollToBottom();
    } catch (e) {
      setStatus('发送失败: ' + e.message);
    }
  }

  function init() {
    if (!rt().isAvailable) {
      setStatus('原生桥不可用（需在 RustTavern 应用内打开）');
      return;
    }
    try {
      state().snapshot();
    } catch (e) {
      setStatus('状态初始化失败: ' + e.message);
      return;
    }
    refreshAndRender();
    loadScriptsAndNotify();

    const btn = sendBtn();
    if (btn) btn.addEventListener('click', send);
    const topAction = document.getElementById('rt-topbar-action');
    if (topAction) topAction.addEventListener('click', () => {
      if (window.openFloatingWindow) {
        window.openFloatingWindow({
          id: 'compat_tools',
          title: '前端工具',
          width: 300,
          height: 230,
          modal: false,
          html: '<div style="color:#e6edf3;font-size:13px;line-height:1.6"><strong>兼容前端宿主</strong><p style="color:#9aa6bd">这里承载交互卡片、预设面板和脚本悬浮窗。消息中的 HTML 卡片会在上方聊天流中展开。</p><div style="padding:10px;border:1px solid rgba(141,168,255,.25);border-radius:12px;background:rgba(141,168,255,.08)">TavernHelper / STscript 已接入</div></div>'
        });
      }
    });
    const addButton = document.getElementById('rt-add');
    if (addButton) addButton.addEventListener('click', () => {
      if (window.openFloatingWindow) window.openFloatingWindow({ id: 'attachment_tools', title: '文件卡片', width: 300, height: 190, html: '<div style="color:#e6edf3;font-size:13px"><strong>附件 / 文件卡片</strong><p style="color:#9aa6bd">从消息中的文件卡片打开预览、下载或表单操作。</p></div>' });
    });
    const commandButton = document.getElementById('rt-command');
    if (commandButton) commandButton.addEventListener('click', () => {
      if (window.openFloatingWindow) window.openFloatingWindow({ id: 'script_tools', title: '脚本 / STscript', width: 320, height: 260, html: '<div style="color:#e6edf3;font-size:13px"><strong>脚本面板</strong><p style="color:#9aa6bd">预设和脚本创建的悬浮窗统一挂载在聊天层，不覆盖消息输入区。</p></div>' });
    });
    const input = inputEl();
    if (input) {
      input.addEventListener('keydown', (e) => {
        if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); send(); }
      });
    }
    // Expose helper for native-side JS eval if needed.
    window.RustTavernUI = {
      onNativeMessagesChanged: () => { refreshAndRender(); },
      reloadScripts: () => loadScriptsAndNotify(),
    };
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init);
  else init();
})();
