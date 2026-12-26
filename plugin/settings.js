/* Deal Hunter — settings page.
 *
 * Stores paths and search preferences in /kv. The page cannot reach the engine
 * itself: it asks main.js over BroadcastChannel, and main.js drives the Node
 * worker. Nothing here writes the engine's config.yaml — preferences are
 * applied in memory for the calls that follow.
 */

const CHANNEL = 'deal-hunter';
const PATH_KEYS = ['engine_dir', 'python_exe', 'config_file', 'output_dir', 'log_level'];
const NUMBER_KEYS = ['search_timeout_minutes', 'winners', 'max_sites', 'pages_per_site', 'max_rounds',
  'alerts_days', 'alerts_threshold_pct', 'watchlist_alert_pct', 'search_limit',
  'prune_after_days'];
const TEXT_KEYS = ['country', 'domain', 'condition_default', 'browser_id', 'browser_headless',
  'cdp_endpoint', 'detail_enrichment'];
const ALL_KEYS = PATH_KEYS.concat(NUMBER_KEYS, TEXT_KEYS, ['shops_enable', 'shops_disable']);

const channel = new BroadcastChannel(CHANNEL);
const $ = function (id) { return document.getElementById(id); };

/* Chosen shop ids, kept in memory until Save. */
let shopState = null;

function setResult(text, kind, detail) {
  const box = $('result');
  box.className = 'status' + (kind ? ' ' + kind : '');
  box.textContent = text;
  $('detail').textContent = detail || '';
  box.scrollIntoView({ block: 'nearest' });
}

function flash(text) {
  $('saved').textContent = text;
  setTimeout(function () { $('saved').textContent = ''; }, 2600);
}

/* /kv is a whole-document PUT, so preserve keys this page does not own. A failed
 * read throws: saving on top of an empty document would erase everything. */
async function readKv() {
  const response = await fetch('/kv');
  if (!response.ok) throw new Error('The stored settings could not be read (' + response.status + ').');
  const body = await response.json();
  return (body && (body.values || body.kv || body)) || {};
}

async function writeKv(next) {
  const response = await fetch('/kv', { method: 'PUT', body: JSON.stringify(next) });
  if (!response.ok) throw new Error('Could not save settings (' + response.status + ').');
}

function asList(value) {
  if (Array.isArray(value)) return value.filter(Boolean);
  if (typeof value === 'string' && value.trim()) return value.split(',').map(function (i) { return i.trim(); }).filter(Boolean);
  return [];
}

async function load() {
  const stored = await readKv();
  const simpleKeys = ALL_KEYS.filter(function (key) {
    return key !== 'shops_enable' && key !== 'shops_disable';
  });
  for (const key of simpleKeys) {
    const value = stored[key];
    $(key).value = value === undefined || value === null || value === 'default' ? '' : String(value);
  }
  if (!$('search_timeout_minutes').value) $('search_timeout_minutes').value = '15';
  shopState = {
    enable: asList(stored.shops_enable),
    disable: asList(stored.shops_disable)
  };
}

function collect() {
  const patch = {};
  for (const key of PATH_KEYS.concat(NUMBER_KEYS, TEXT_KEYS)) {
    const value = String($(key).value || '').trim();
    patch[key] = value;
  }
  return patch;
}

function fill(detail) {
  if (!detail) return;
  const lines = [];
  if (detail.engine_dir) lines.push('engine: ' + detail.engine_dir);
  if (detail.python) lines.push('python: ' + detail.python);
  if (detail.config_file) lines.push('config: ' + detail.config_file);
  const overrides = (detail.overrides && detail.overrides.applied) || [];
  if (overrides.length) lines.push('overrides in effect: ' + overrides.join(', '));

  if (detail.search) {
    const s = detail.search;
    lines.push('market: ' + s.user_country + ' · winners: ' + s.winners_count +
      ' · max shops: ' + (s.max_sites || 'no cap') + ' · pages/shop: ' + s.pages_per_site +
      ' · rounds: ' + s.max_rounds);
    lines.push('enabled shops (' + (s.enabled_sites || []).length + '): ' + (s.enabled_sites || []).join(', '));
  }
  if (detail.judging) {
    const j = detail.judging;
    lines.push('judging: ' + (j.mode || 'deterministic') + ' — no model is called');
  }
  if (detail.browser) {
    lines.push('browser: ' + (detail.browser.browser_id || 'auto') +
      ' · ' + (detail.browser.headless ? 'hidden' : 'visible') +
      ' · cdp ' + detail.browser.cdp_endpoint);
  }
  if (detail.database) {
    lines.push('stored deals: ' + detail.database.deals + ' · runs: ' + detail.database.runs +
      ' · newest: ' + (detail.database.newest_seen || '—'));
    const bySite = detail.database.by_site || {};
    const parts = Object.keys(bySite).map(function (k) { return k + ' ' + bySite[k]; });
    if (parts.length) lines.push('by site: ' + parts.join(', '));
  }
  if (Array.isArray(detail.browsers)) {
    const found = detail.browsers.filter(function (b) { return b.installed; })
      .map(function (b) { return (b.name || b.id); });
    lines.push('browsers found: ' + (found.length ? found.join(', ') : 'none'));
  }
  if (detail.selected_browser) {
    lines.push('browser selected: ' + detail.selected_browser);
  }
  if (detail.browser_ready === false) {
    lines.push('no browser is usable right now: install Chrome/Brave/Edge or set a DevTools endpoint');
  }
  if (detail.note) lines.push(detail.note);
  $('detail').textContent = lines.join('\n');
}

/**
 * Ask main.js to run one bridge call on this page's behalf.
 * @param {string} action "status", "health" or "sites"
 * @param {number} timeoutMs how long to wait
 * @returns {Promise<object|null>}
 */
function ask(action, timeoutMs) {
  return new Promise(function (resolve) {
    const reqId = 'settings-' + Math.random().toString(36).slice(2);
    const onMessage = function (event) {
      const msg = event.data;
      if (msg && msg.type === 'settings-response' && msg.reqId === reqId) {
        channel.removeEventListener('message', onMessage);
        clearTimeout(timer);
        resolve(msg);
      }
    };
    channel.addEventListener('message', onMessage);
    const timer = setTimeout(function () {
      channel.removeEventListener('message', onMessage);
      resolve(null);
    }, timeoutMs || 60000);
    // Wake first: a sleeping main.js has no listener yet and would miss the request.
    fetch('/wake').catch(function () { /* already awake */ }).then(function () {
      channel.postMessage({ type: 'settings-request', reqId: reqId, action: action });
    });
  });
}

function renderShops(sites, enabled) {
  const container = $('shops');
  container.innerHTML = '';
  const list = sites.filter(function (site) { return site.configured; });
  if (!list.length) {
    $('shopnote').textContent = 'The engine reports no configured shops. Add them to config.yaml.';
    return;
  }
  $('shopnote').textContent = list.length + ' configured shops · ' + enabled.length + ' active for this plugin.';
  for (const site of list) {
    const label = document.createElement('label');
    const box = document.createElement('input');
    box.type = 'checkbox';
    box.checked = enabled.indexOf(site.id) !== -1;
    box.dataset.id = site.id;
    box.addEventListener('change', function () {
      const id = site.id;
      if (box.checked) {
        shopState.enable = shopState.enable.filter(function (x) { return x !== id; }).concat([id]);
        shopState.disable = shopState.disable.filter(function (x) { return x !== id; });
      } else {
        shopState.disable = shopState.disable.filter(function (x) { return x !== id; }).concat([id]);
        shopState.enable = shopState.enable.filter(function (x) { return x !== id; });
      }
      label.className = box.checked ? '' : 'off';
      flash('Changed ' + id + ' — press Save all.');
    });
    label.className = box.checked ? '' : 'off';
    label.appendChild(box);
    const text = document.createElement('span');
    text.textContent = site.id + (site.status && site.status !== 'working' ? ' (' + site.status + ')' : '');
    label.appendChild(text);
    container.appendChild(label);
  }
}

$('save').addEventListener('click', async function () {
  try {
    const invalid = NUMBER_KEYS.map($).find(function (field) { return !field.checkValidity(); });
    if (invalid) {
      invalid.reportValidity();
      return;
    }
    const next = Object.assign({}, await readKv(), collect());
    // An emptied field means "use the engine value again", so its key goes away.
    for (const key of PATH_KEYS.concat(NUMBER_KEYS, TEXT_KEYS)) {
      if (next[key] === '') delete next[key];
    }
    if (shopState) {
      if (shopState.enable.length) next.shops_enable = shopState.enable;
      else delete next.shops_enable;
      if (shopState.disable.length) next.shops_disable = shopState.disable;
      else delete next.shops_disable;
    }
    await writeKv(next);
    flash('Saved.');
    if (!$('detail').textContent) setResult('Saved. Press Check engine to verify.', 'ok');
  } catch (err) {
    setResult(err.message || 'Save failed.', 'bad');
  }
});

let resetArmed = null;

function disarmReset() {
  clearTimeout(resetArmed);
  resetArmed = null;
  $('reset').textContent = 'Reset plugin settings';
}

$('reset').addEventListener('click', async function () {
  if (!resetArmed) {
    $('reset').textContent = 'Press again to reset';
    resetArmed = setTimeout(disarmReset, 5000);
    return;
  }
  disarmReset();
  try {
    const current = await readKv();
    for (const key of ALL_KEYS) delete current[key];
    await writeKv(current);
    for (const key of ALL_KEYS) {
      if ($(key) && $(key).tagName !== 'DIV') $(key).value = '';
    }
    shopState = { enable: [], disable: [] };
    $('shops').innerHTML = '';
    $('shopnote').textContent = 'Plugin settings cleared; the engine values apply again.';
    flash('Reset.');
  } catch (err) {
    setResult(err.message || 'Reset failed.', 'bad');
  }
});

$('clear').addEventListener('click', async function () {
  setResult('Clearing the search cache…', '');
  const answer = await ask('cache-clear', 90000);
  if (!answer) {
    setResult('The plugin did not answer.', 'bad');
    return;
  }
  if (!answer.ok) {
    setResult(answer.message || 'Cache clear failed.', 'bad', answer.hint || '');
    return;
  }
  const data = answer.status || {};
  const stats = data.stats || {};
  setResult(
    'Cache cleared (' + (data.cleared === undefined ? '?' : data.cleared) + ' entries).',
    'ok',
    'entries now: ' + (stats.entries === undefined ? '?' : stats.entries) +
      ' · cached deals: ' + (stats.deals === undefined ? '?' : stats.deals)
  );
});

$('check').addEventListener('click', async function () {
  setResult('Checking the engine…', '');
  const answer = await ask('status', 90000);
  if (!answer) {
    setResult('The engine did not answer in time.', 'bad',
      'Check the engine folder and the Python path, then try again.');
    return;
  }
  if (!answer.ok) {
    setResult(answer.message || 'The engine reported a failure.', 'bad', answer.hint || '');
    return;
  }
  setResult('Engine reachable.', 'ok');
  fill(answer.status);
  await refreshShops();
});

async function refreshShops() {
  const answer = await ask('sites', 90000);
  if (!answer || !answer.ok) {
    $('shopnote').textContent = 'The shops could not be loaded. ' +
      ((answer && [answer.message, answer.hint].filter(Boolean).join(' ')) || 'The engine did not answer in time.');
    return;
  }
  const sites = (answer.status && answer.status.sites) || [];
  const enabledAnswer = await ask('status', 90000);
  const enabled = (enabledAnswer && enabledAnswer.ok && enabledAnswer.status.search)
    ? enabledAnswer.status.search.enabled_sites || []
    : [];
  renderShops(sites, enabled);
}

$('loadshops').addEventListener('click', async function () {
  $('shopnote').textContent = 'Loading the catalogue…';
  await refreshShops();
});

$('health').addEventListener('click', async function () {
  setResult('Checking the engine and the browser…', '');
  const answer = await ask('health', 120000);
  if (!answer) {
    setResult('No answer in time.', 'bad', 'Check the engine folder and the Python path, then try again.');
    return;
  }
  if (!answer.ok) {
    setResult(answer.message || 'The check failed.', 'bad', answer.hint || '');
    return;
  }
  const ready = Boolean(answer.status && answer.status.browser_ready);
  setResult(
    ready
      ? 'Search is ready: the engine answers and a browser is available.'
      : 'The engine answers, but no browser was found. Install Chrome, Brave or Edge, or set a DevTools endpoint.',
    ready ? 'ok' : 'bad'
  );
  fill(answer.status);
});

load().catch(function (err) { setResult(err.message || 'The stored settings could not be read.', 'bad'); });
