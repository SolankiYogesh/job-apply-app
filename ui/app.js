const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);
const FIELDS = ['resume_path', 'provider', 'model', 'base_url', 'gmail', 'country_code'];

let toast;
function say(text, bad) {
  clearTimeout(toast);
  $('msg').hidden = !text;
  $('msg').textContent = text || '';
  $('msg').className = bad ? 'bad' : '';
  if (text && !bad) toast = setTimeout(() => ($('msg').hidden = true), 6000);
}
$('msg').onclick = () => ($('msg').hidden = true);

async function busy(button, label, work) {
  const old = button.textContent;
  button.disabled = true;
  button.textContent = label;
  say('');
  try { await work(); } catch (e) { say(String(e), true); }
  button.disabled = false;
  button.textContent = old;
}

function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
}

function show(tab) {
  document.querySelectorAll('main section').forEach((s) => (s.hidden = s.id !== tab));
  document.querySelectorAll('nav button').forEach((b) => b.classList.toggle('on', b.dataset.tab === tab));
}

function card(d) {
  const channel = el('select', {}, ...[['email', 'Email'], ['whatsapp', 'WhatsApp'], ['manual', 'Not set']].map(([v, t]) => el('option', { value: v, textContent: t })));
  channel.value = d.channel;
  const to = el('input', { value: d.to, type: 'email', placeholder: 'name@company.com' });
  const phone = el('input', { value: d.phone, placeholder: 'With country code' });
  const subject = el('input', { value: d.subject, className: 'subject', ariaLabel: 'Subject' });
  const body = el('textarea', { value: d.body, rows: 14, ariaLabel: 'Cover letter' });
  const note = el('input', { placeholder: 'What should change? For example: shorter, mention offline sync', ariaLabel: 'Change request' });
  const save = () => invoke('update_draft', { id: d.id, channel: channel.value, to: to.value, phone: phone.value, subject: subject.value, body: body.value });
  const action = (text, label, work, cls = '') => {
    const b = el('button', { textContent: text, className: cls });
    b.onclick = () => busy(b, label, work);
    return b;
  };
  const toField = el('label', {}, 'Email to', to);
  const phoneField = el('label', {}, 'WhatsApp number', phone);
  const postmark = el('span', { className: 'postmark' });
  const send = action('Approve and send', 'Sending…', async () => {
    await save();
    const done = await invoke('approve_send', { id: d.id });
    await refresh();
    say(done);
  }, 'primary');
  const sync = () => {
    toField.hidden = channel.value === 'whatsapp';
    phoneField.hidden = channel.value === 'email';
    postmark.textContent = { email: 'By email', whatsapp: 'By WhatsApp', manual: 'No recipient yet' }[channel.value];
    send.textContent = channel.value === 'whatsapp' ? 'Approve and open WhatsApp' : 'Approve and send';
  };
  channel.onchange = sync;
  sync();
  return el('article', { className: 'card' },
    el('div', { className: 'card-head' }, el('div', {},
      el('h2', { textContent: [d.role || 'Application', d.company].filter(Boolean).join(' · ') }),
      el('div', { className: 'source', textContent: d.source }))),
    ...d.warnings.map((w) => el('p', { className: 'warn', textContent: w })),
    el('div', { className: 'work' },
      el('div', { className: 'sheet' }, postmark, subject, body),
      el('div', { className: 'side' },
        el('label', {}, 'Send by', channel), toField, phoneField,
        action('View resume', 'Opening…', () => invoke('open_pdf', { id: d.id })),
        el('details', {}, el('summary', { textContent: 'Job post' }), el('pre', { textContent: d.jd })))),
    el('div', { className: 'row revise' },
      note,
      action('Apply changes', 'Rewriting…', async () => {
        if (!note.value.trim()) throw 'Type what should change';
        await save();
        await invoke('revise_draft', { id: d.id, feedback: note.value });
        await refresh();
      })),
    el('div', { className: 'actions' },
      action('Delete', 'Deleting…', async () => {
        await invoke('delete_draft', { id: d.id });
        await refresh();
      }, 'quiet danger'),
      send));
}

const cards = new Map();
function renderReview(list) {
  const box = $('review');
  if (!box.firstChild) box.append(el('header', {}, el('h1', { textContent: 'Review' }), el('p')));
  box.firstChild.lastChild.textContent = list.length ? 'Read each letter and resume before you approve it' : '';
  box.querySelector('.empty')?.remove();
  const keep = new Set(list.map((d) => d.id));
  for (const [id, entry] of cards) if (!keep.has(id)) { entry.node.remove(); cards.delete(id); }
  list.forEach((d, i) => {
    const json = JSON.stringify(d);
    let entry = cards.get(d.id);
    if (!entry || entry.json !== json) {
      const node = card(d);
      if (entry) entry.node.replaceWith(node);
      entry = { json, node };
      cards.set(d.id, entry);
    }
    if (box.children[i + 1] !== entry.node) box.insertBefore(entry.node, box.children[i + 1] || null);
  });
  if (!list.length) box.append(empty('Nothing to review', 'Add a job post'));
}

function empty(text, label) {
  return el('div', { className: 'empty' }, el('div', { textContent: text }), el('button', { textContent: label, onclick: () => show('new') }));
}

function checkIcon() {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  const path = document.createElementNS(ns, 'path');
  path.setAttribute('d', 'M4 12.5 9.5 18 20 6');
  svg.append(path);
  return svg;
}

async function refresh() {
  const state = await invoke('get_state');
  const review = state.drafts.filter((d) => d.status === 'review');
  const done = state.drafts.filter((d) => d.status !== 'review');
  $('count').textContent = review.length || '';
  renderReview(review);
  $('sent').replaceChildren(el('header', {}, el('h1', { textContent: 'Sent' })), ...(done.length ? done.map((d) =>
    el('div', { className: 'sent-row' }, checkIcon(),
      el('div', { className: 'what' },
        el('span', { textContent: [d.role || 'Application', d.company].filter(Boolean).join(' · ') }),
        el('small', { className: 'to', textContent: d.channel === 'whatsapp' ? `WhatsApp opened for +${d.phone}` : `Emailed to ${d.to}` })))) : [empty('Nothing sent yet', 'Add a job post')]));
  return state;
}

function form() {
  return { ...Object.fromEntries(FIELDS.map((f) => [f, $(f).value])), keep_pdf: $('keep_pdf').checked };
}

async function save() {
  await invoke('save_settings', { value: form(), gmailPassword: $('gmail_password').value, apiKey: $('api_key').value });
  $('gmail_password').value = '';
  $('api_key').value = '';
  await load();
}

// The parser's JSON shape varies by model, so collect any strings it gives.
const strings = (v) => (typeof v === 'string' ? [v] : v && typeof v === 'object' ? Object.values(v).flatMap(strings) : []);

function renderProfile(p) {
  if (!p.name) return $('profile').replaceChildren();
  const years = p.years_experience ? `${p.years_experience}`.replace(/\s*years?.*/i, '') + ' years' : '';
  $('profile').replaceChildren(el('div', { className: 'profile' },
    el('h2', { textContent: p.name }),
    el('p', { textContent: [p.headline, years, p.location].filter((x) => typeof x === 'string' && x).join(' · ') }),
    el('div', { className: 'chips' }, ...strings(p.skills).slice(0, 24).map((t) => el('span', { textContent: t })))));
}

async function load() {
  const state = await refresh();
  for (const f of FIELDS) if (state.settings[f]) $(f).value = state.settings[f];
  $('keep_pdf').checked = state.settings.keep_pdf;
  $('gmail_password').placeholder = state.has_gmail_password ? 'Saved. Type to replace.' : 'Leave blank to keep a saved one';
  $('api_key').placeholder = state.has_api_key ? 'Saved. Type to replace.' : '';
  renderProfile(state.profile || {});
}

document.querySelectorAll('nav button').forEach((b) => (b.onclick = () => show(b.dataset.tab)));
$('app_password').onclick = () => invoke('open_app_password').catch((e) => say(String(e), true));
$('save').onclick = () => busy($('save'), 'Saving…', async () => { await save(); say('Saved'); });
$('pick').onclick = () => busy($('pick'), 'Choosing…', async () => {
  const path = await window.__TAURI__.dialog.open({ filters: [{ name: 'Resume', extensions: ['html', 'htm', 'pdf'] }] });
  if (path) { $('resume_path').value = path; await save(); }
});
$('parse').onclick = () => busy($('parse'), 'Parsing…', async () => { await save(); await invoke('parse_resume'); await load(); say('Resume parsed. Check the details below.'); });
$('preview').onclick = () => busy($('preview'), 'Preparing…', async () => {
  await save();
  const warnings = await invoke('preview_resume');
  say(warnings.join('\n') || 'Preview opened', warnings.length > 0);
});
$('test_ai').onclick = () => busy($('test_ai'), 'Testing…', async () => { await save(); say('AI replied: ' + (await invoke('test_ai'))); });
$('test_gmail').onclick = () => busy($('test_gmail'), 'Testing…', async () => { await save(); await invoke('test_gmail'); say('Gmail login works'); });
// Queue: one task at a time, kept across restarts.
let queue = [];
let running = false;
try { queue = JSON.parse(localStorage.getItem('queue')) || []; } catch { queue = []; }
queue.forEach((t) => { if (t.state === 'working') t.state = 'waiting'; });

function renderQueue() {
  try { localStorage.setItem('queue', JSON.stringify(queue)); } catch { /* queue still works for this session */ }
  $('queued').textContent = queue.length || '';
  $('queue').replaceChildren(el('h2', { textContent: queue.length ? 'Queue' : '' }), ...queue.map((t) => {
    const status = t.state === 'working' ? 'Generating…' : t.state === 'failed' ? t.error : 'Waiting';
    const row = el('div', { className: 'task ' + t.state },
      el('span', { className: 'dot' }),
      el('div', { className: 'what' }, el('span', { textContent: t.input.slice(0, 120) }), el('small', { textContent: status })));
    if (t.state === 'failed') row.append(el('button', { textContent: 'Retry', onclick: () => { t.state = 'waiting'; renderQueue(); work(); } }));
    if (t.state !== 'working') row.append(el('button', { textContent: 'Remove', onclick: () => { queue = queue.filter((x) => x !== t); renderQueue(); } }));
    return row;
  }));
}

async function work() {
  if (running) return;
  running = true;
  let task;
  while ((task = queue.find((t) => t.state === 'waiting'))) {
    task.state = 'working';
    renderQueue();
    try {
      await invoke('create_application', { input: task.input });
      queue = queue.filter((t) => t !== task);
      await refresh();
      say('Ready for review');
    } catch (e) {
      task.state = 'failed';
      task.error = String(e);
    }
    renderQueue();
  }
  running = false;
}

function enqueue() {
  const text = $('input').value.trim();
  if (!text) return say('Paste a link or a job description first', true);
  const lines = text.split(/\s+/);
  const inputs = lines.every((l) => l.startsWith('https://')) ? lines : [text];
  for (const input of new Set(inputs)) {
    if (!queue.some((t) => t.input === input)) queue.push({ input, state: 'waiting' });
  }
  $('input').value = '';
  $('input').focus();
  say('');
  renderQueue();
  work();
}
$('generate').onclick = enqueue;

renderQueue();
load().then(work).catch((e) => say(String(e), true));
