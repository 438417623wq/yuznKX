/*
 * RustTavern compatibility runtime — STscript-compatible slash command interpreter.
 * Supports command pipes, variables, conditionals, loops, generation and message operations.
 */
(function () {
  'use strict';
  const rt = () => window.RustTavernBridge;
  const state = () => window.RustTavernState;
  const TH = () => window.TavernHelper;

  function splitPipe(input) {
    // Split on | but honour quoted segments and escaped pipes.
    const parts = [];
    let cur = '';
    let quote = null;
    for (let i = 0; i < input.length; i++) {
      const ch = input[i];
      if (ch === '\\' && i + 1 < input.length) { cur += input[i + 1]; i++; continue; }
      if (quote) {
        if (ch === quote) { quote = null; } else { cur += ch; }
        continue;
      }
      if (ch === '"' || ch === "'") { quote = ch; continue; }
      if (ch === '|') { parts.push(cur.trim()); cur = ''; continue; }
      cur += ch;
    }
    if (cur.trim().length || parts.length === 0) parts.push(cur.trim());
    return parts.filter((p) => p.length > 0);
  }

  function parseArgs(text) {
    const out = [];
    let cur = '';
    let quote = null;
    for (let i = 0; i < text.length; i++) {
      const ch = text[i];
      if (ch === '\\' && i + 1 < text.length) { cur += text[i + 1]; i++; continue; }
      if (quote) {
        if (ch === quote) quote = null; else cur += ch;
        continue;
      }
      if (ch === '"' || ch === "'") { quote = ch; continue; }
      if (/\s/.test(ch)) {
        if (cur.length) { out.push(cur); cur = ''; }
        continue;
      }
      cur += ch;
    }
    if (cur.length) out.push(cur);
    return out;
  }

  // Parse flags like key=value and named keys from a command body.
  function parseParams(body) {
    const tokens = parseArgs(body);
    const positional = [];
    const named = {};
    for (const t of tokens) {
      const eq = t.indexOf('=');
      if (eq > 0 && !t.startsWith('http')) {
        named[t.slice(0, eq)] = t.slice(eq + 1);
      } else {
        positional.push(t);
      }
    }
    return { positional, named, tokens };
  }

  function expand(text, out) {
    return window.RustTavernMacros.expand(String(text == null ? '' : text));
  }

  function num(v) { const n = parseFloat(v); return Number.isFinite(n) ? n : 0; }

  function evalCondition(expr) {
    // Supports ==, !=, >=, <=, >, <, and truthy values.
    const m = String(expr).match(/^(.+?)\s*(==|!=|>=|<=|>|<)\s*(.+)$/);
    if (m) {
      const left = m[1].trim(); const op = m[2]; const right = m[3].trim();
      const ln = num(left); const rn = num(right);
      const bothNum = !Number.isNaN(Number(left)) && !Number.isNaN(Number(right));
      const l = bothNum ? ln : String(left);
      const r = bothNum ? rn : String(right);
      switch (op) {
        case '==': return l == r;
        case '!=': return l != r;
        case '>=': return Number(l) >= Number(r);
        case '<=': return Number(l) <= Number(r);
        case '>': return Number(l) > Number(r);
        case '<': return Number(l) < Number(r);
      }
    }
    const v = String(expr).trim();
    if (v === '' || v === 'false' || v === '0' || v === 'no' || v === 'off') return false;
    return true;
  }

  let stopRequested = false;

  /**
   * Executes a slash command script. Returns final pipe value or result object.
   */
  function execute(input, options) {
    stopRequested = false;
    const lines = String(input || '').replace(/\r\n/g, '\n').split('\n');
    const ctx = {
      pipe: options && options.pipe !== undefined ? String(options.pipe) : '',
      vars: {},
      depth: 0,
      stopped: false,
      lastResult: null,
      args: (options && options.args) || [],
    };
    const output = runLines(lines, 0, lines.length, ctx);
    return output;
  }

  function runLines(lines, start, end, ctx) {
    let i = start;
    let last = ctx.pipe;
    while (i < end) {
      const raw = lines[i].trim();
      if (!raw || raw.startsWith('//') || raw.startsWith('#')) { i++; continue; }
      // Block commands.
      if (raw.startsWith('/if')) {
        const body = raw.replace(/^\/if\s*/, '');
        const expr = expand(body.replace(/^.*?\?/, '').trim());
        const cond = raw.includes('?') ? evalCondition(expand(body.split('?')[0].trim())) : true;
        // Find matching /else and /endif.
        let depth = 1; let elseIdx = -1; let j = i + 1;
        for (; j < end; j++) {
          const l = lines[j].trim();
          if (l.startsWith('/if ') || l === '/if') depth++;
          else if (l === '/endif' || l.startsWith('/endif ')) { depth--; if (depth === 0) break; }
          else if (depth === 1 && (l === '/else' || l.startsWith('/else '))) elseIdx = j;
        }
        if (cond) {
          last = runLines(lines, i + 1, elseIdx >= 0 ? elseIdx : j, ctx);
        } else if (elseIdx >= 0) {
          last = runLines(lines, elseIdx + 1, j, ctx);
        }
        i = j + 1;
        continue;
      }
      if (raw.startsWith('/while') || raw.startsWith('/for')) {
        i = runLoop(lines, i, end, ctx);
        last = ctx.pipe;
        continue;
      }
      // Pipe chain.
      const segments = splitPipe(raw);
      let pipe = ctx.pipe;
      for (const seg of segments) {
        if (!seg.startsWith('/')) {
          // Plain text echo.
          pipe = expand(seg);
          continue;
        }
        if (ctx.stopped) break;
        if (seg === '/return' || seg.startsWith('/return ')) {
          const val = seg.slice(8).trim();
          pipe = val ? expand(val) : pipe;
          return pipe;
        }
        const res = execCommand(seg, pipe, ctx);
        if (res && res.stop) { ctx.stopped = true; break; }
        if (res !== undefined && res !== null) pipe = String(res);
        ctx.lastResult = res;
      }
      last = pipe;
      ctx.pipe = '';
      i++;
    }
    return last;
  }

  function runLoop(lines, i, end, ctx) {
    const raw = lines[i].trim();
    let isWhile = raw.startsWith('/while');
    let bodyStart = i + 1;
    let depth = 1; let j = i + 1;
    for (; j < end; j++) {
      const l = lines[j].trim();
      if (l.startsWith('/while') || l.startsWith('/for')) depth++;
      else if (l === '/end' || l.startsWith('/end ')) { depth--; if (depth === 0) break; }
    }
    let iterations = 0;
    const maxIter = 1000;
    const condBody = isWhile ? raw.replace(/^\/while\s*/, '') : null;
    if (isWhile) {
      while (evalCondition(expand(condBody)) && iterations < maxIter) {
        iterations++;
        runLines(lines, bodyStart, j, ctx);
        if (ctx.stopped) break;
      }
    } else {
      // /for {var} in a..b
      const m = raw.match(/^\/for\s+(\w+)\s+in\s+(.+)$/);
      if (m) {
        const varName = m[1];
        const spec = expand(m[2]).trim();
        let values = [];
        const range = spec.match(/^(-?\d+)\s*(?:\.\.|to)\s*(-?\d+)$/);
        const stepMatch = spec.match(/^(-?\d+)\s*(?:\.\.|to)\s*(-?\d+)\s*(?:step|by)\s*(-?\d+)$/);
        if (stepMatch) {
          const a = Number(stepMatch[1]); const b = Number(stepMatch[2]); const step = Number(stepMatch[3]) || 1;
          for (let v = a; step > 0 ? v <= b : v >= b; v += step) values.push(v);
        } else if (range) {
          const a = Number(range[1]); const b = Number(range[2]);
          for (let v = a; v <= b; v++) values.push(v);
        } else if (spec.startsWith('[')) {
          try { values = JSON.parse(spec.replace(/'/g, '"')); } catch (_) { values = spec.slice(1, -1).split(',').map((s) => s.trim()); }
        } else {
          values = spec.split(',').map((s) => s.trim()).filter(Boolean);
        }
        for (const v of values) {
          if (iterations++ >= maxIter) break;
          ctx.pipe = String(v);
          runLines(lines, bodyStart, j, ctx);
          if (ctx.stopped) break;
        }
      }
    }
    return j + 1;
  }

  function execCommand(seg, pipe, ctx) {
    const spaceIdx = seg.indexOf(' ');
    const cmd = (spaceIdx < 0 ? seg.slice(1) : seg.slice(1, spaceIdx)).toLowerCase();
    const bodyRaw = spaceIdx < 0 ? '' : seg.slice(spaceIdx + 1);
    const body = expand(bodyRaw);
    const params = parseParams(body);
    const named = params.named;
    const args = params.positional;
    const inputText = pipe !== '' ? pipe : '';

    switch (cmd) {
      case 'echo': return body;
      case 'pass': return pipe;
      case 'setvar': {
        const [name, ...rest] = args.length >= 2 ? args : body.split('::').map((s) => s.trim());
        const value = rest.length ? rest.join(' ') : '';
        rt().call('variables.set', { scope: 'chat', key: name, value });
        return value;
      }
      case 'getvar': {
        const name = (args[0] || '').trim();
        return String(rt().call('variables.get', { scope: 'chat', key: name }).value ?? '');
      }
      case 'addvar': {
        const name = (args[0] || '').trim();
        const delta = num(args[1] || 0);
        const cur = num(rt().call('variables.get', { scope: 'chat', key: name }).value);
        const next = cur + delta;
        const out = Number.isInteger(next) ? String(next) : String(next);
        rt().call('variables.set', { scope: 'chat', key: name, value: out });
        return out;
      }
      case 'incvar': case 'decvar': {
        const name = (args[0] || '').trim();
        const cur = num(rt().call('variables.get', { scope: 'chat', key: name }).value);
        const next = cmd === 'incvar' ? cur + 1 : cur - 1;
        rt().call('variables.set', { scope: 'chat', key: name, value: String(next) });
        return String(next);
      }
      case 'setglobalvar': {
        const name = (args[0] || '').trim();
        const value = args.slice(1).join(' ');
        rt().call('variables.set', { scope: 'global', key: name, value });
        return value;
      }
      case 'getglobalvar': {
        const name = (args[0] || '').trim();
        return String(rt().call('variables.get', { scope: 'global', key: name }).value ?? '');
      }
      case 'addglobalvar': {
        const name = (args[0] || '').trim();
        const cur = num(rt().call('variables.get', { scope: 'global', key: name }).value);
        const next = cur + num(args[1] || 0);
        rt().call('variables.set', { scope: 'global', key: name, value: String(next) });
        return String(next);
      }
      case 'flushvar': {
        const name = (args[0] || '').trim();
        rt().call('variables.delete', { scope: 'chat', key: name });
        return '';
      }
      case 'roll': {
        const m = (args[0] || 'd20').match(/^(\d*)d(\d+)([+-]\d+)?$/i);
        if (!m) return '0';
        return window.RustTavernMacros.rollDice(args[0]);
      }
      case 'random': {
        if (!args.length) return '';
        return args[Math.floor(Math.random() * args.length)];
      }
      case 'send': {
        const text = body || pipe;
        if (!text) return '';
        // Append user message through generation path: use native messages.append if available.
        try {
          rt().call('messages.append', { role: 'user', content: text });
          state().invalidate();
          window.RustTavernEvents.emit('message_sent', { message: text });
          if (window.RustTavernUI && window.RustTavernUI.onNativeMessagesChanged) window.RustTavernUI.onNativeMessagesChanged();
        } catch (e) {
          rt().log('error', 'send failed: ' + e.message);
        }
        return pipe;
      }
      case 'sys': case 'system': {
        const text = body || pipe;
        try {
          rt().call('messages.append', { role: 'system', content: text });
          state().invalidate();
          if (window.RustTavernUI && window.RustTavernUI.onNativeMessagesChanged) window.RustTavernUI.onNativeMessagesChanged();
        } catch (_) {}
        return pipe;
      }
      case 'gen': case 'generate': {
        const res = window.SillyTavern.getContext().generate('normal', {
          user_input: named.input || undefined,
        });
        return res;
      }
      case 'genraw': {
        const prompt = named.prompt || body || pipe;
        return TH().generateRaw({ user_input: prompt, system: named.system || '' });
      }
      case 'stop': {
        rt().call('messages.stopGeneration', {});
        return pipe;
      }
      case 'continue': {
        const res = window.SillyTavern.getContext().generate('continue', {});
        return res;
      }
      case 'delete': {
        const target = (args[0] || '').trim();
        const msgs = state().messages();
        const idx = target === '' ? msgs.length - 1 : Number(target);
        if (msgs[idx]) rt().call('messages.delete', { id: msgs[idx].message_id });
        state().invalidate();
        if (window.RustTavernUI && window.RustTavernUI.onNativeMessagesChanged) window.RustTavernUI.onNativeMessagesChanged();
        return pipe;
      }
      case 'edit': {
        const msgs = state().messages();
        const target = msgs[msgs.length - 1];
        if (target) rt().call('messages.edit', { id: target.message_id, content: body || pipe });
        state().invalidate();
        return pipe;
      }
      case 'messages': {
        // /messages {index} {role}
        const list = state().messages();
        const idx = Number(args[0] || 0);
        const m = list[idx];
        return m ? JSON.stringify(m) : '';
      }
      case 'swipe': {
        const msgs = state().messages();
        const target = msgs[msgs.length - 1];
        if (target && target.swipes && target.swipes.length > 1) {
          const next = (target.swipe_id + 1) % target.swipes.length;
          rt().call('messages.switchSwipe', { id: target.message_id, index: next });
          state().invalidate();
        }
        return pipe;
      }
      case 'world': {
        const action = (args[0] || '').toLowerCase();
        if (action === 'list') return TH().getWorldbookNames().join('\n');
        if (action === 'get' && args[1]) return JSON.stringify(TH().getWorldbook(args[1]));
        return pipe;
      }
      case 'character': {
        const action = (args[0] || '').toLowerCase();
        if (action === 'list') return TH().getCharacterNames().join('\n');
        return pipe;
      }
      case 'preset': {
        const action = (args[0] || '').toLowerCase();
        if (action === 'list') return TH().getPresetNames().join('\n');
        if (action === 'set' && args[1]) { TH().setPreset(args[1]); return args[1]; }
        return pipe;
      }
      case 'inject': {
        const content = args.join(' ') || '';
        TH().injectPrompts([{ id: 'slash_inject_' + Date.now(), role: named.role || 'system', content, depth: named.depth !== undefined ? Number(named.depth) : null }]);
        return pipe;
      }
      case 'uninject': {
        TH().uninjectPrompts(args);
        return pipe;
      }
      case 'repeat': {
        // /repeat {count} {command}
        const count = Math.max(0, Math.min(100, Number(args[0] || 1)));
        const rest = body.slice(String(args[0] || '').length).trim();
        let out = pipe;
        for (let k = 0; k < count; k++) out = execCommand('/' + rest, out, ctx);
        return out;
      }
      case 'delay': {
        // Async delay is not awaited by synchronous script interpreter; schedule and return.
        const ms = Math.max(0, Math.min(10000, Number(args[0] || 0)));
        return new Promise((resolve) => setTimeout(() => resolve(pipe), ms));
      }
      default:
        rt().log('warn', 'unhandled slash command: /' + cmd);
        return pipe;
    }
  }

  window.RustTavernSTScript = {
    execute,
    splitPipe,
    parseArgs,
  };
})();
