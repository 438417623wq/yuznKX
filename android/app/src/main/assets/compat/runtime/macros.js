/*
 * RustTavern compatibility runtime — SillyTavern macro substitution.
 * Uses live variables via the native bridge so macros reflect persisted state.
 */
(function () {
  'use strict';

  const rt = () => window.RustTavernBridge;
  const state = () => window.RustTavernState;

  function stringify(v) {
    if (v === null || v === undefined) return '';
    if (typeof v === 'string') return v;
    if (typeof v === 'object') return JSON.stringify(v);
    return String(v);
  }

  let rngState = (Date.now() ^ 0x9e3779b9) >>> 0;
  function nextRandom() {
    // xorshift32
    rngState ^= rngState << 13; rngState >>>= 0;
    rngState ^= rngState >>> 17;
    rngState ^= rngState << 5; rngState >>>= 0;
    return rngState / 0xFFFFFFFF;
  }

  function getVar(name) {
    return rt().call('variables.get', { scope: 'chat', key: name }).value;
  }
  function setVar(name, value) {
    return rt().call('variables.set', { scope: 'chat', key: name, value: value });
  }
  function getGlobalVar(name) {
    return rt().call('variables.get', { scope: 'global', key: name }).value;
  }
  function setGlobalVar(name, value) {
    return rt().call('variables.set', { scope: 'global', key: name, value: value });
  }

  function currentFields(extra) {
    const s = state() ? state().snapshot() : null;
    const context = window.SillyTavern ? window.SillyTavern.getContext() : null;
    const character = (context && context.characters && context.characters[context.characterId]) || {};
    const chat = context ? context.chat : [];
    const last = chat.length ? chat[chat.length - 1] : null;
    const lastUser = [...chat].reverse().find((m) => m.is_user);
    return Object.assign({
      user: (context && context.name1) || 'User',
      char: character.name || (context && context.name2) || 'Assistant',
      description: character.description || '',
      personality: character.personality || '',
      scenario: character.scenario || '',
      persona: (window.RustTavernState && state().personaDescription()) || '',
      mesExamples: character.mes_example || '',
      lastMessage: last ? (last.mes || '') : '',
      lastUserMessage: lastUser ? (lastUser.mes || '') : '',
      input: last && last.is_user ? (last.mes || '') : '',
      charVersion: character.character_version || '',
      model: (context && context.model) || '',
    }, extra || {});
  }

  function rollDice(spec) {
    spec = String(spec || '').trim().toLowerCase();
    const m = spec.match(/^(\d*)d(\d+)([+-]\d+)?$/);
    if (!m) return '0';
    const n = Math.max(1, Math.min(100, parseInt(m[1] || '1', 10)));
    const sides = Math.max(1, parseInt(m[2], 10));
    const mod = m[3] ? parseInt(m[3], 10) : 0;
    let total = 0;
    for (let i = 0; i < n; i++) total += Math.floor(nextRandom() * sides) + 1;
    return String(total + mod);
  }

  function evalMacro(inner, fields, depth) {
    const trimmed = inner.trim();
    const sep = trimmed.indexOf('::');
    const head = sep >= 0 ? trimmed.slice(0, sep).trim() : trimmed;
    const tail = sep >= 0 ? trimmed.slice(sep + 2) : '';
    if (tail.includes('{{') && depth > 0) {
      // Arguments may contain nested macros.
      return expandSimple(head + '::' + expand(tail, fields, depth - 1), fields, depth);
    }
    switch (head) {
      case 'user': return fields.user;
      case 'char': return fields.char;
      case 'description': return fields.description;
      case 'personality': return fields.personality;
      case 'scenario': return fields.scenario;
      case 'persona': return fields.persona;
      case 'mesExamples': case 'mes_example': return fields.mesExamples;
      case 'lastMessage': return fields.lastMessage;
      case 'lastUserMessage': return fields.lastUserMessage;
      case 'input': return fields.input;
      case 'charVersion': return fields.charVersion;
      case 'model': return fields.model;
      case 'newline': return '\n';
      case 'trim': return tail.trim();
      case 'reverse': return tail.split('').reverse().join('');
      case 'noop': return '';
      case 'getvar': case 'getchatvar': {
        const v = getVar(tail.trim());
        return stringify(v);
      }
      case 'setvar': case 'setchatvar': {
        const [name, ...rest] = tail.split('::');
        const val = rest.join('::');
        setVar(name.trim(), val);
        return '';
      }
      case 'addvar': case 'addchatvar': {
        const [name, ...rest] = tail.split('::');
        const delta = parseFloat(rest.join('::')) || 0;
        const cur = parseFloat(stringify(getVar(name.trim()))) || 0;
        const next = cur + delta;
        const out = Number.isInteger(next) ? String(next) : String(next);
        setVar(name.trim(), out);
        return out;
      }
      case 'getglobalvar': return stringify(getGlobalVar(tail.trim()));
      case 'setglobalvar': {
        const [name, ...rest] = tail.split('::');
        setGlobalVar(name.trim(), rest.join('::'));
        return '';
      }
      case 'addglobalvar': {
        const [name, ...rest] = tail.split('::');
        const delta = parseFloat(rest.join('::')) || 0;
        const cur = parseFloat(stringify(getGlobalVar(name.trim()))) || 0;
        const next = cur + delta;
        setGlobalVar(name.trim(), String(next));
        return String(next);
      }
      case 'random': case 'pick': {
        const options = tail.split('::');
        if (!options.length) return '';
        const idx = Math.min(options.length - 1, Math.floor(nextRandom() * options.length));
        return options[idx];
      }
      case 'roll': return rollDice(tail);
      case 'var': return stringify(getVar(tail.trim()));
      default: return null;
    }
  }

  function expandSimple(text, fields, depth) {
    if (typeof text !== 'string' || text.indexOf('{{') < 0) return text;
    let out = '';
    let i = 0;
    while (i < text.length) {
      const open = text.indexOf('{{', i);
      if (open < 0) { out += text.slice(i); break; }
      out += text.slice(i, open);
      const close = text.indexOf('}}', open + 2);
      if (close < 0) { out += text.slice(open); break; }
      const inner = text.slice(open + 2, close);
      if (inner.includes('{{')) {
        // Nested macro: find matching close by scanning.
        let nestedDepth = 0;
        let j = open;
        let end = -1;
        while (j < text.length - 1) {
          if (text.startsWith('{{', j)) { nestedDepth++; j += 2; continue; }
          if (text.startsWith('}}', j)) {
            nestedDepth--; j += 2;
            if (nestedDepth === 0) { end = j; break; }
            continue;
          }
          j++;
        }
        if (end < 0) { out += text.slice(open); break; }
        const fullInner = text.slice(open + 2, end - 2);
        const expandedInner = expand(fullInner, fields, depth - 1);
        out += expandedInner;
        i = end;
        continue;
      }
      const result = evalMacro(inner, fields, depth);
      out += result === null || result === undefined ? '{{' + inner + '}}' : result;
      i = close + 2;
    }
    return out;
  }

  function expand(text, fields, depth) {
    depth = depth === undefined ? 4 : depth;
    let cur = text;
    for (let d = 0; d < depth; d++) {
      const next = expandSimple(cur, fields, depth);
      if (next === cur) break;
      cur = next;
    }
    return cur;
  }

  window.RustTavernMacros = {
    expand: (text, extraFields) => expand(String(text == null ? '' : text), currentFields(extraFields), 4),
    fields: currentFields,
    evalMacro,
    rollDice,
  };
})();
