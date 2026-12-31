'use strict';
const $ = (id) => document.getElementById(id);
function theme() {
  try {
    const v = localStorage.getItem('toolsite.theme');
    document.documentElement.style.colorScheme = ['light', 'dark'].includes(v) ? v : '';
  } catch {}
}
theme();
addEventListener('storage', theme);
const fmtTime = (n) => String(Math.floor(n / 60)).padStart(2, '0') + ':' + String(n % 60).padStart(2, '0');
const usd = (n) =>
  n.toLocaleString('en-US', { style: 'currency', currency: 'USD', maximumFractionDigits: 0 });
function csv(name, rows) {
  const url = URL.createObjectURL(
    new Blob([rows.map((r) => r.join(',')).join('\r\n')], { type: 'text/csv' }),
  );
  const a = document.createElement('a');
  a.href = url;
  a.download = name + '.csv';
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 2000);
}
function stats(items) {
  $('stats').innerHTML = items
    .map(
      ([label, value, warn]) =>
        '<div><span>' +
        label +
        '</span><strong class="' +
        (warn ? 'bad' : '') +
        '">' +
        value +
        '</strong></div>',
    )
    .join('');
}
function setup(tool, example, initial, render, exportRows) {
  const app = document.body.dataset.app;
  document.body.classList.add('model');
  const args = { ...initial };
  $('nav').innerHTML =
    '<a href="/">← Apps</a><span class="brand"><img alt="" src="/icon/' +
    app +
    '">' +
    document.title +
    '</span><span class="grow"></span><small>Sample data</small><button id="connect">Connect AI</button><a href="/account">Account</a>';
  document
    .querySelector('main')
    .insertAdjacentHTML(
      'beforeend',
      '<footer><span>Sample data · Save scenarios to compare them in this tab.</span><a href="https://github.com/bherbruck/toolsite/tree/demo/toolsite-ai/demo">View source ↗</a></footer>',
    );
  document.body.insertAdjacentHTML(
    'beforeend',
    '<dialog id="mcp"><h2>Connect to ' +
      document.title +
      '</h2><p>Use this app’s read-only tool with Claude or ChatGPT. Sign in with your Toolsite Demo account when prompted.</p><label for="endpoint">MCP server URL</label><input id="endpoint" readonly><div class="actions"><button id="copy">Copy URL</button><a id="claude" rel="noopener noreferrer" target="_blank">Add to Claude ↗</a><a id="chat" href="https://chatgpt.com/plugins" rel="noopener noreferrer" target="_blank">ChatGPT ↗</a></div><p id="copied" role="status"></p><p>In ChatGPT, choose Add custom MCP server, paste the URL and select OAuth.</p><p>Try asking “' +
      example +
      '”</p><form method="dialog"><button>Close</button></form></dialog>',
  );
  const url = location.origin + '/p/' + app + '/mcp';
  $('endpoint').value = url;
  $('claude').href =
    'https://claude.ai/customize/connectors?modal=add-custom-connector&connectorName=' +
    encodeURIComponent('Toolsite ' + document.title) +
    '&connectorUrl=' +
    encodeURIComponent(url);
  $('connect').onclick = () => $('mcp').showModal();
  $('chat').onclick = $('copy').onclick = async () => {
    try {
      await navigator.clipboard.writeText(url);
      $('copied').textContent = 'URL copied.';
    } catch {
      $('endpoint').select();
      $('copied').textContent = 'Copy the selected URL.';
    }
  };
  let timer,
    version = 0,
    result,
    controller;
  const controls = [...document.querySelectorAll('[data-field]')];
  const refreshPlans = comparisons(app, args, update);
  const refreshFields = exactValues(controls, update);
  function update(patch = {}, wait = 0) {
    $('capture').disabled = true;
    Object.assign(args, patch);
    for (const el of controls) {
      const value = args[el.dataset.field];
      if (el.type === 'checkbox') el.checked = value;
      else el.value = value;
    }
    refreshFields(args);
    clearTimeout(timer);
    const run = ++version;
    controller?.abort();
    $('export').disabled = true;
    $('message').textContent = '';
    $('stats').setAttribute('aria-busy', 'true');
    timer = setTimeout(async () => {
      controller = new AbortController();
      try {
        const r = await fetch('./api/tools/' + tool, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ arguments: args }),
          signal: controller.signal,
        });
        if (!r.ok || r.redirected) throw Error(String(r.status));
        const data = await r.json();
        if (run !== version) return;
        render(data, args, update);
        result = data;
        refreshPlans();
        $('export').disabled = false;
      } catch (e) {
        if (run === version) {
          $('message').innerHTML =
            'Could not refresh the model. <button id="retry">Retry</button> or <a href="/auth/login?next=/p/' +
            app +
            '/">sign in again</a>.';
          $('retry').onclick = () => update();
        }
      } finally {
        if (run === version) $('stats').removeAttribute('aria-busy');
      }
    }, wait);
  }
  for (const el of controls)
    el.oninput = () =>
      update(
        {
          [el.dataset.field]:
            el.type === 'checkbox'
              ? el.checked
              : el.dataset.string !== undefined
                ? el.value
                : Number(el.value),
        },
        el.type === 'range' ? 110 : 0,
      );
  $('reset').onclick = () => update(initial);
  $('export').onclick = () => csv(app, exportRows(result));
  update();
  return update;
}

// Only explicitly saved sample scenarios survive a reload in this tab.
function comparisons(app, args, load) {
  const key = 'toolsite.demo.scenarios.v2.' + app;
  let plans = [],
    metrics = [];
  try {
    const list = JSON.parse(sessionStorage.getItem(key));
    if (Array.isArray(list))
      plans = list
        .filter((p) => p?.args && Array.isArray(p.metrics) && typeof p.name === 'string')
        .slice(0, 10);
  } catch {}
  $('stats').insertAdjacentHTML(
    'afterend',
    `
 <section id="plans"><div class="row">
 <button id="showPlans" aria-expanded="false" aria-controls="planTable">Saved scenarios</button>
 <button id="capture" disabled>+ Save scenario</button></div>
 <div id="planTable" hidden><div class="scroll"><table><thead></thead><tbody></tbody></table></div>
 <p id="planNote">Saved in this browser tab. Restore any scenario to work with its inputs.</p></div>
 </section>
 <dialog id="savePlan"><form id="scenarioForm"><h2>Save scenario</h2><label for="planName">Name</label><input id="planName" required pattern=".*\\S.*" maxlength="48" autocomplete="off">
 <div class="actions"><button type="button" id="cancelPlan">Cancel</button><button class="primary">Save</button></div></form></dialog>`,
  );
  const table = $('planTable').querySelector('table');
  function show(open) {
    $('planTable').hidden = !open;
    $('showPlans').setAttribute('aria-expanded', String(open));
  }
  $('showPlans').onclick = () => show($('planTable').hidden);
  function draw() {
    $('showPlans').textContent = 'Saved scenarios (' + plans.length + ')';
    $('capture').disabled = plans.length >= 10;
    $('capture').textContent = plans.length >= 10 ? '10 scenarios saved' : '+ Save scenario';
    table.tHead.replaceChildren();
    table.tBodies[0].replaceChildren();
    const head = table.tHead.insertRow();
    const labels = Array.from($('stats').querySelectorAll('span'), (s) => s.textContent).slice(
      0,
      metrics.length,
    );
    for (const name of ['Scenario', ...labels, 'Actions']) {
      const cell = document.createElement('th');
      cell.textContent = name;
      head.append(cell);
    }
    for (const plan of [{ name: 'Current', metrics }, ...plans]) {
      const row = table.tBodies[0].insertRow();
      for (const s of [plan.name, ...plan.metrics]) row.insertCell().textContent = s;
      const actions = row.insertCell();
      if (!plan.args) continue;
      for (const name of ['Restore', 'Remove']) {
        const btn = document.createElement('button');
        btn.textContent = name;
        btn.setAttribute('aria-label', name + ' ' + plan.name);
        btn.onclick = () => {
          if (name === 'Restore') {
            load(plan.args);
            return;
          }
          plans = plans.filter((p) => p !== plan);
          persist();
        };
        actions.append(btn);
      }
    }
  }
  function persist() {
    try {
      sessionStorage.setItem(key, JSON.stringify(plans));
    } catch {
      $('planNote').textContent = 'Storage unavailable. Comparisons will clear on reload.';
    }
    draw();
    show(true);
  }
  $('capture').onclick = () => {
    $('planName').value = 'Plan ' + (plans.length + 1);
    $('savePlan').showModal();
    $('planName').select();
  };
  $('cancelPlan').onclick = () => $('savePlan').close();
  $('scenarioForm').onsubmit = (e) => {
    e.preventDefault();
    const name = $('planName').value.trim();
    if (!name || plans.length >= 10) return;
    plans.unshift({ args: structuredClone(args), metrics: [...metrics], name });
    $('savePlan').close();
    persist();
  };
  return () => {
    metrics = Array.from($('stats').querySelectorAll('strong'), (s) => s.textContent);
    if (app === 'runway') metrics.pop(); // The pinned reference is independent of the scenario.
    draw();
  };
}
function exactValues(controls, commit) {
  const fields = [];
  for (const slider of controls.filter((el) => el.type === 'range')) {
    const key = slider.dataset.field;
    const out = $(key + 'Out');
    const title = out.parentNode.firstChild.textContent.trim();
    const input = document.createElement('input');
    const time = slider.dataset.format === 'time';
    const unit = slider.dataset.format === 'usd' ? 'USD' : slider.dataset.unit || '';
    const format = (n) => (time ? fmtTime(Number(n)) : String(n));
    input.type = time ? 'time' : 'number';
    input.step = time ? 60 : 1;
    input.min = format(slider.min);
    input.max = format(slider.max);
    input.className = 'precise';
    input.title = 'From ' + input.min + ' to ' + input.max;
    input.setAttribute('aria-label', title + ' exact value ' + unit);
    slider.setAttribute('aria-label', title);
    slider.step = 1;
    const label = slider.parentElement,
      group = document.createElement('div');
    group.className = 'adjustment';
    label.replaceWith(group);
    const heading = document.createElement('div');
    heading.className = 'rangeTitle';
    const suffix = document.createElement('small');
    suffix.textContent = unit;
    heading.append(title, input, suffix);
    group.append(heading, slider);
    fields.push({ key, input, format });
    input.onchange = () => {
      if (!input.value || !input.validity.valid) {
        input.value = format(slider.value);
        $('message').textContent = title + ' must be between ' + input.min + ' and ' + input.max + '.';
        return;
      }
      const value = time ? input.valueAsNumber / 60000 : input.valueAsNumber;
      if (value !== +slider.value) commit({ [key]: value });
    };
    input.onkeydown = (e) => {
      if (e.key === 'Enter') input.blur();
      if (e.key === 'Escape') {
        input.value = format(slider.value);
        input.blur();
      }
    };
  }
  return (args) => {
    for (const { key, input, format } of fields) input.value = format(args[key]);
  };
}

// Drag items between lanes with a mouse, a finger on the grip, or arrow keys.
// Lanes are [data-lane], items are [data-item]. axis is the direction items
// flow within a lane. drop(item, lane, index) receives the new position.
function movable(root, axis, drop) {
  let drag, focus;
  const marker = document.createElement('i');
  marker.className = 'dropMarker ' + axis;
  const itemsIn = (lane, skip) =>
    [...lane.querySelectorAll('[data-item]')].filter((el) => el.dataset.item !== skip);
  function locate(e) {
    const under = document
      .elementsFromPoint(e.clientX, e.clientY)
      .find((el) => root.contains(el) && el.closest('[data-lane]'));
    const lane = under?.closest('[data-lane]');
    if (!lane) return null;
    const items = itemsIn(lane, drag.id);
    const before = items.findIndex((el) => {
      const r = el.getBoundingClientRect();
      return axis === 'y' ? e.clientY < r.top + r.height / 2 : e.clientX < r.left + r.width / 2;
    });
    return { lane, items, index: before < 0 ? items.length : before };
  }
  function clear() {
    marker.remove();
    drag?.ghost?.remove();
    drag?.el.classList.remove('lifted');
    root.classList.remove('moving');
  }
  root.addEventListener('pointerdown', (e) => {
    const el = e.target.closest('[data-item]');
    if (!el || e.button || drag) return;
    if (e.pointerType !== 'mouse' && !e.target.closest('.grip')) return;
    drag = { el, id: el.dataset.item, x: e.clientX, y: e.clientY, pointer: e.pointerId };
  });
  addEventListener('pointermove', (e) => {
    if (!drag || e.pointerId !== drag.pointer) return;
    if (!drag.ghost) {
      if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 5) return;
      const box = drag.el.getBoundingClientRect();
      drag.ghost = drag.el.cloneNode(true);
      drag.ghost.classList.add('ghost');
      drag.ghost.removeAttribute('data-item');
      drag.ghost.style.cssText += `;width:${box.width}px;height:${box.height}px;left:${box.left}px;top:${box.top}px`;
      // Stay inside the root so lane colors and scoped styles still apply.
      root.append(drag.ghost);
      drag.el.classList.add('lifted');
      root.classList.add('moving');
    }
    e.preventDefault();
    drag.ghost.style.translate = `${e.clientX - drag.x}px ${e.clientY - drag.y}px`;
    drag.spot = locate(e);
    if (!drag.spot) return marker.remove();
    const { lane, items, index } = drag.spot;
    if (axis === 'y') {
      const list = lane.querySelector('[data-list]') || lane;
      list.insertBefore(marker, items[index] || null);
    } else {
      const ref = items[index] || items.at(-1);
      marker.style.left = ref
        ? (items[index] ? ref.offsetLeft - 3 : ref.offsetLeft + ref.offsetWidth + 1) + 'px'
        : '0';
      (lane.querySelector('[data-list]') || lane).append(marker);
    }
  });
  const end = (e) => {
    if (!drag || e.pointerId !== drag.pointer) return;
    const { ghost, spot, id } = drag;
    clear();
    drag = null;
    if (!ghost) return;
    // Swallow the click that follows a drag.
    const swallow = (event) => event.stopPropagation();
    addEventListener('click', swallow, { capture: true, once: true });
    setTimeout(() => removeEventListener('click', swallow, true));
    if (spot && e.type === 'pointerup') drop(+id, +spot.lane.dataset.lane, spot.index);
  };
  addEventListener('pointerup', end);
  addEventListener('pointercancel', end);
  root.addEventListener('keydown', (e) => {
    const el = e.target.closest('[data-item]');
    const step = { ArrowUp: ['y', -1], ArrowDown: ['y', 1], ArrowLeft: ['x', -1], ArrowRight: ['x', 1] }[e.key];
    if (e.target !== el || !step) return;
    e.preventDefault();
    const lane = el.closest('[data-lane]'),
      index = itemsIn(lane).indexOf(el);
    focus = el.dataset.item;
    if (step[0] === axis) {
      const next = index + step[1];
      if (next >= 0 && next < itemsIn(lane).length) drop(+focus, +lane.dataset.lane, next);
    } else {
      const next = root.querySelector(`[data-lane="${+lane.dataset.lane + step[1]}"]`);
      if (next) drop(+focus, +next.dataset.lane, Math.min(index, itemsIn(next).length));
    }
  });
  // Call after redrawing so a keyboard move keeps its place.
  return () => {
    if (focus) root.querySelector(`[data-item="${focus}"]`)?.focus({ preventScroll: true });
    focus = null;
  };
}
// Take an ID out of whichever lane holds it and put it at a new position.
function relocate(lanes, id, lane, index) {
  const next = lanes.map((ids) => ids.filter((i) => i !== id));
  next[lane].splice(index, 0, id);
  return next;
}
const icon = (d) => `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`;
// Slide items from where they were to where a redraw puts them.
function glide(root, selector, draw) {
  const old = new Map();
  for (const el of root.querySelectorAll(selector)) old.set(el.dataset.item, el.getBoundingClientRect());
  draw();
  if (!old.size || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  for (const el of root.querySelectorAll(selector)) {
    const from = old.get(el.dataset.item),
      to = el.getBoundingClientRect();
    if (!from || (Math.abs(from.left - to.left) < 1 && Math.abs(from.top - to.top) < 1)) continue;
    el.animate(
      [{ transform: `translate(${from.left - to.left}px, ${from.top - to.top}px)`, zIndex: 4 }, { transform: 'none', zIndex: 4 }],
      { duration: 420, easing: 'cubic-bezier(.2,.8,.2,1)' },
    );
  }
}
