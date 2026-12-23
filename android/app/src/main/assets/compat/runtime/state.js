/*
 * RustTavern compatibility runtime — live state snapshot and syncing helpers.
 */
(function () {
  'use strict';
  const rt = () => window.RustTavernBridge;

  class TavernState {
    constructor() {
      this.snap = null;
      this._dirty = true;
      this._meta = {};
      this._chatVars = {};
    }
    refresh() {
      try {
        const p = rt().call('compat.snapshot', {});
        this.snap = p;
        this._meta = p.chatMetadata || {};
        this._chatVars = p.chatVariables || {};
        this._dirty = false;
      } catch (e) {
        rt().log('error', 'state refresh failed: ' + (e && e.message));
        this.snap = this.snap || {};
      }
      return this.snap;
    }
    invalidate() { this._dirty = true; }
    snapshot() {
      if (this._dirty || !this.snap) this.refresh();
      return this.snap || {};
    }
    force() { this._dirty = true; return this.snapshot(); }
    session() { return this.snapshot().session || null; }
    sessionId() { const s = this.session(); return s ? s.id : ''; }
    characterId() { return this.snapshot().ownerCharacterId || ''; }
    personaDescription() {
      const p = this.snapshot().persona;
      return p ? (p.description || '') : '';
    }
    messages() {
      const arr = this.snapshot().messages || [];
      return arr.map((m) => this.toStMessage(m));
    }
    messageById(id) {
      const arr = this.snapshot().messages || [];
      return arr.find((m) => m.id === id) || null;
    }
    latestMessage() {
      const arr = this.messages();
      return arr.length ? arr[arr.length - 1] : null;
    }
    toStMessage(m) {
      const idx = (this.snapshot().messages || []).findIndex((x) => x.id === m.id);
      return {
        name: m.role === 'user' ? ((this.snapshot().persona && this.snapshot().persona.name) || 'User') : this.characterName(),
        is_user: m.role === 'user',
        is_system: m.role === 'system',
        send_date: new Date(m.created_at || Date.now()).toISOString(),
        mes: m.content || '',
        swipes: (m.swipes && m.swipes.length ? m.swipes : [m.content || '']),
        swipe_id: m.swipe_id || 0,
        swipe_info: (m.swipes || []).map((s) => ({})),
        extra: Object.assign({}, m.variables || {}, { id: m.id, branch_id: m.branch_id }),
        variables: Object.assign({}, m.variables || {}),
        message_id: m.id,
        messageId: m.id,
        index: idx,
      };
    }
    character() {
      const snap = this.snapshot();
      const id = snap.ownerCharacterId || (snap.session && snap.session.character_id);
      if (!id) return null;
      const chars = window.SillyTavern ? window.SillyTavern.getContext().characters : [];
      return chars.find((c) => c && (c.character_id === id || c.avatar === id)) || chars[0] || null;
    }
    characterName() {
      const c = this.character();
      return (c && c.name) || 'Assistant';
    }
  }

  window.RustTavernState = new TavernState();
})();
