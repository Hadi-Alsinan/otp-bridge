/*
 * OTP Bridge background script.
 *
 * The only part of the extension that talks to the companion app, at
 * http://127.0.0.1:<port>, using the token it was paired with. Pages never get
 * the token; content scripts ask this script for codes instead.
 *
 * The browser stops and restarts it whenever it likes. Codes and the pairing
 * are not kept in memory, so that does not matter for them. What it remembers
 * of the mailbox between looks is lost in a restart, and mail that arrives
 * around one is left alone (see mail.js).
 */
'use strict';

const api = globalThis.browser ?? globalThis.chrome;

// Chromium runs this file alone and loads the rest here; Firefox loads both
// from the manifest.
if (typeof importScripts === 'function') importScripts('mail.js');
const Mail = globalThis.OtpBridgeMail;

const VERSION = api.runtime.getManifest().version;
const BROWSER = /Firefox\//.test(navigator.userAgent) ? 'firefox'
  : /Edg\//.test(navigator.userAgent) ? 'edge'
    : /OPR\//.test(navigator.userAgent) ? 'opera' : 'chrome';
const CLIENT = `extension/${VERSION} ${BROWSER}`;

const APP_ID = 'otp-bridge';
const FRESH_MS = 3 * 60 * 1000;          // how long a code is offered next to a field
const MENU_MAX_AGE_MS = 10 * 60 * 1000;  // how old a code the right-click menu may use
const MENU_ID = 'otp-bridge-fill';
const LOOPBACK_HOSTS = ['127.0.0.1', 'localhost', '[::1]'];

// --- pairing ------------------------------------------------------------------

async function getPairing() {
  const { pairing } = await api.storage.local.get('pairing');
  return pairing && typeof pairing.baseUrl === 'string' && typeof pairing.token === 'string' ? pairing : null;
}

/** "http://127.0.0.1:<port>" for a page served by the companion, else null. */
function loopbackBase(urlString) {
  try {
    const url = new URL(urlString);
    if (url.protocol !== 'http:' || !LOOPBACK_HOSTS.includes(url.hostname)) return null;
    return `http://127.0.0.1:${url.port || '80'}`;
  } catch {
    return null;
  }
}

async function call(pairing, path, { method = 'GET', body = null, timeoutMs = 8000 } = {}) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    const headers = { Authorization: `Bearer ${pairing.token}`, 'X-OTP-Bridge-Client': CLIENT };
    if (body) headers['Content-Type'] = 'application/json';
    const response = await fetch(pairing.baseUrl + path, {
      method,
      headers,
      body: body ? JSON.stringify(body) : undefined,
      signal: controller.signal,
      cache: 'no-store',
      credentials: 'omit',
    });
    if (response.status === 401) return { ok: false, error: 'rejected' };
    if (!response.ok) return { ok: false, error: `http-${response.status}` };
    const data = await response.json();
    return data && typeof data === 'object' ? data : { ok: false, error: 'bad-answer' };
  } catch {
    return { ok: false, error: 'offline' };
  } finally {
    clearTimeout(timer);
  }
}

async function verify(candidate) {
  const status = await call(candidate, '/api/status', { timeoutMs: 4000 });
  return status.ok === true && status.app === APP_ID;
}

async function savePairing(baseUrl, token) {
  await api.storage.local.set({ pairing: { baseUrl, token, pairedAt: Date.now() } });
}

/**
 * The dashboard page offers its token. A first pairing is accepted, and so is
 * a new token from the address already paired with. Switching to a different
 * address needs the user to disconnect in the popup first: any page served
 * from this computer could otherwise point the extension at itself.
 */
async function handlePairOffer(message, sender) {
  const baseUrl = loopbackBase(sender.url || '');
  if (!baseUrl || sender.frameId !== 0) return { ok: false, reason: 'not-local' };
  if (typeof message.token !== 'string' || !/^[A-Za-z0-9_-]{20,64}$/.test(message.token)) {
    return { ok: false, reason: 'bad-token' };
  }
  const current = await getPairing();
  if (current && current.baseUrl === baseUrl && current.token === message.token) {
    return { ok: await verify(current), reason: 'unreachable', version: VERSION };
  }
  if (current && current.baseUrl !== baseUrl) {
    return { ok: false, reason: 'paired-elsewhere', version: VERSION };
  }
  const candidate = { baseUrl, token: message.token };
  if (!await verify(candidate)) return { ok: false, reason: 'unreachable', version: VERSION };
  await savePairing(baseUrl, message.token);
  return { ok: true, version: VERSION };
}

/** The popup's manual route: the private dashboard link, pasted by the user. */
async function handlePairLink(message) {
  let url;
  try {
    url = new URL(String(message.link || '').trim());
  } catch {
    return { ok: false, reason: 'bad-link' };
  }
  const baseUrl = loopbackBase(url.href);
  const token = url.searchParams.get('k');
  if (!baseUrl || !token) return { ok: false, reason: 'bad-link' };
  if (!await verify({ baseUrl, token })) return { ok: false, reason: 'unreachable' };
  await savePairing(baseUrl, token);
  return { ok: true };
}

// --- codes --------------------------------------------------------------------

function forPage(entry) {
  return {
    id: entry.id,
    code: entry.code,
    sender: entry.sender || null,
    receivedAt: entry.receivedAt,
    domain: entry.domain || null,
    frameDomain: entry.frameDomain || null,
  };
}

async function handlePoll(message) {
  const pairing = await getPairing();
  if (!pairing) return { ok: false, error: 'unpaired' };
  const rev = Number(message.rev) || 0;
  const wait = Math.max(0, Math.min(20, Number(message.wait) || 0));
  // A page asks only while it shows a code field, so this is when a code in
  // the mailbox is worth looking for. The companion answers as soon as it has one.
  const stopWatching = watchMail(pairing);
  let answer;
  try {
    answer = await call(pairing, `/api/codes?rev=${rev}&wait=${wait}`, { timeoutMs: (wait + 6) * 1000 });
  } finally {
    stopWatching();
  }
  if (!answer.ok) return { ok: false, error: answer.error || 'offline' };
  const codes = (answer.codes || [])
    .filter((entry) => !entry.usedAt && answer.now - entry.receivedAt < FRESH_MS)
    .map(forPage);
  return { ok: true, rev: answer.rev, now: answer.now, freshMs: FRESH_MS, codes };
}

async function handleUsed(message) {
  const pairing = await getPairing();
  if (!pairing || !/^[a-f0-9]{1,64}$/.test(String(message.id))) return { ok: false };
  return call(pairing, `/api/codes/${message.id}/used`, { method: 'POST', body: {} });
}

async function handleStatus() {
  const pairing = await getPairing();
  if (!pairing) return { ok: true, paired: false };
  const state = await call(pairing, '/api/state', { timeoutMs: 4000 });
  if (!state.ok) return { ok: true, paired: true, online: false, error: state.error, baseUrl: pairing.baseUrl };
  return {
    ok: true,
    paired: true,
    online: true,
    now: state.now,
    version: state.version,
    computerName: state.computerName,
    dashboardUrl: `${pairing.baseUrl}/?k=${encodeURIComponent(pairing.token)}`,
    phone: {
      setupAt: state.phone.setupAt,
      lastCodeAt: state.phone.lastCodeAt,
      hostStale: state.phone.hostStale === true,
    },
    codes: (state.codes || []).map((entry) => ({ ...forPage(entry), preview: entry.preview || null, usedAt: entry.usedAt })),
  };
}

// --- codes that arrive by email ---------------------------------------------------
//
// Gmail gives a browser that is signed in to it a list of its unread mail. With
// the user's say-so (a switch in the popup), that list is read while a page
// waits for a code, and what is new in it goes to the companion on this
// computer, which finds the code. Nothing of the mail is stored here: only
// which entries were listed, when, and a mark that stands for their words.
//
// When a new email's conversation has an older unread code in it, the list
// shows the older code. Then the new email is opened in Gmail in a tab in the
// background, and its code is read there.
//
// A conversation that a code was taken from is opened the same way, and the
// tab is closed again once Gmail has marked it read. Otherwise the code email
// nobody opened would hide the next code in it. With Gmail's Conversation view
// off, opening marks only the email opened, so an older code that hid a new
// one is opened after it, when its address is known.
//
// All of that takes seconds, because the list has to be asked for again and
// again. So Gmail's inbox page is kept open in a tab in the background as well
// while a code is expected. Gmail adds new mail to it by itself, and the
// content script in that tab passes on the rows that have just arrived. A row
// carries its email's own id, so it cannot be mistaken for an older one. The
// list stays in use next to it: for the other accounts, for a conversation
// whose row may show another of its emails, and for when Gmail's page changes.

const MAIL_ORIGIN = 'https://mail.google.com';
const MAIL_ACCESS = { origins: [`${MAIL_ORIGIN}/*`] };
const MAIL_MAX_ACCOUNTS = 4;               // Google accounts signed in side by side
const MAIL_QUICK_MS = 4000;                // how often to look while a code is expected
const MAIL_QUICK_FOR_MS = 3 * 60 * 1000;   // after this long without a break, look less often
const MAIL_SLOW_MS = 15000;
const MAIL_SEEN_MAX = 2000;                // entries remembered: an earlier email is only recognised while it is one of them
const MAIL_CLEAR_CHECK_MS = 2000;          // how often to ask Gmail whether an opened conversation is read yet
const MAIL_CLEAR_CHECKS = 15;              // and how many times, before the tab is closed anyway
const MAIL_CLEAR_MOVE_ON = 5;              // checks before the next email of a conversation is opened anyway
const MAIL_CLEAR_AT_ONCE = 3;              // tabs open at the same time, at most
const MAIL_CLEAR_FORGET_MS = 2 * 60 * 1000;
const MAIL_READ_EVERY_MS = 400;            // how often to ask an opened Gmail tab for the email's text
const MAIL_READ_TRIES = 60;                // and how many times: Gmail can take a while to load
const INBOX_IDLE_MS = 30 * 1000;           // Gmail's inbox page is closed when no page has needed it for this long
const INBOX_FOR_MS = 5 * 60 * 1000;        // and after this long without a break
const INBOX_CHECK_MS = 5000;
const STARTED_AT = Date.now();

let mailLook = null;         // the look in progress; pages that wait together share it
let mailLookedAt = 0;
let mailWantedAt = 0;        // when a page last waited for a code
let mailWaitingSince = 0;    // when the current stretch of waiting began
let mailAccounts = { count: MAIL_MAX_ACCOUNTS, at: 0 };
const mailPrevious = new Map();   // account -> what its list looked like at the last look
const mailCleared = new Map();    // account -> entries opened to be marked read, until they leave the list
let mailProblem = null;           // what went wrong at the last look, if anything
let mailClock = 0;                // how far Gmail's clock is ahead of this computer's

async function mailSwitchedOn() {
  const { mail } = await api.storage.local.get('mail');
  return !!mail && mail.on === true;
}

async function mailAllowed() {
  try {
    return !!api.permissions && await api.permissions.contains(MAIL_ACCESS);
  } catch {
    return false;
  }
}

/** One signed-in account's unread mail, or what went wrong. */
async function readMailbox(index) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 8000);
  try {
    const response = await fetch(`${MAIL_ORIGIN}/mail/u/${index}/feed/atom`, {
      credentials: 'include',
      cache: 'no-store',
      signal: controller.signal,
    });
    if (response.status === 401 || response.status === 403) return { problem: 'signed-out' };
    if (!response.ok) return { problem: 'unreadable' };
    const feed = Mail.parseFeed(await response.text());
    if (!feed) return { problem: 'signed-out' };   // a sign-in page came back instead
    // Gmail's own clock decides what is recent, so a wrong clock here does not matter.
    const now = Date.parse(response.headers.get('date') || '') || Date.now();
    mailClock = now - Date.now();
    return { feed, now };
  } catch {
    return { problem: 'unreachable' };
  } finally {
    clearTimeout(timer);
  }
}

async function readMail() {
  const known = Date.now() - mailAccounts.at < 5 * 60 * 1000;
  const limit = known ? mailAccounts.count : MAIL_MAX_ACCOUNTS;
  const boxes = [];
  let problem = null;
  for (let index = 0; index < limit; index += 1) {
    const box = await readMailbox(index);
    if (box.problem) {
      if (index === 0) problem = box.problem;
      break;
    }
    // A number past the last account can show an earlier account again.
    const account = box.feed.account;
    if (index > 0 && (!account || boxes.some((other) => other.feed.account === account))) break;
    boxes.push(box);
  }
  if (!known && boxes.length) mailAccounts = { count: boxes.length, at: Date.now() };
  return { boxes, problem };
}

/** One look at the mailbox. Null when the user has it switched off. */
async function lookAtMail(pairing) {
  // Asked every time: the switch can be turned off while a page is still waiting.
  if (!await mailSwitchedOn() || !await mailAllowed()) return null;
  const { boxes, problem } = await readMail();
  mailProblem = problem;
  const { mailSeen } = await api.storage.local.get('mailSeen');
  const known = Array.isArray(mailSeen) ? mailSeen.filter((note) => note && typeof note === 'object') : [];
  let fresh = [];
  let skipped = [];
  const notes = [];
  const looks = [];
  boxes.forEach((box, index) => {
    const key = box.feed.account || `#${index}`;
    const sorted = Mail.sortMail(box.feed, {
      now: box.now, maxAgeMs: FRESH_MS, known, previous: mailPrevious.get(key), cleared: mailCleared.get(key) || [],
    });
    const where = { key, index };
    fresh.push(...sorted.fresh.map((item) => ({ ...item, ...where })));
    skipped.push(...sorted.skipped.map((item) => ({ ...item, ...where })));
    notes.push(...sorted.notes);
    looks.push([key, sorted.look]);
  });
  // Not again when its code was taken from Gmail's inbox page already.
  const taken = await takenEmails();
  const isNew = (item) => !taken.has(Mail.pageId(item.note.id));
  fresh = fresh.filter(isNew);
  skipped = skipped.filter(isNew);
  let toClear = [];
  if ((fresh.length || skipped.length) && pairing) {
    const answer = await call(pairing, '/api/mail', {
      method: 'POST',
      body: {
        messages: fresh.map(({ from, text }) => ({ from, text })),
        // Mail whose code the list does not show safely. The companion says why
        // on the dashboard. The words go along only for a conversation whose
        // new email may be opened to read its code: the companion says whether
        // the older email holds a code, and keeps nothing of its words.
        skipped: skipped.map(({ from, reason, text, link }) => (reason === 'older' && link ? { from, reason, text } : { from, reason })),
      },
    });
    // Not handed over (the companion is not running): nothing is remembered,
    // so the next look sees the same mail against the same earlier look.
    if (answer.ok !== true) return { accounts: boxes.map((box) => box.feed.account).filter(Boolean), problem };
    const found = Array.isArray(answer.found) ? answer.found : [];
    const skippedFound = Array.isArray(answer.skippedFound) ? answer.skippedFound : [];
    const codes = fresh.filter((item, i) => found[i] === true);
    if (codes.length) await codeTaken(codes.map((item) => Mail.pageId(item.note.id)), codes[0].index);
    toClear = [
      ...codes,
      ...skipped.filter((item, i) => item.reason === 'older' && skippedFound[i] === true).map((item) => ({ ...item, hidden: true })),
    ].filter((item) => item.link);
  }
  // Everything listed is remembered: an entry is not looked at twice, its
  // words are known the next time, and this look is what the next is compared with.
  for (const [key, look] of looks) {
    mailPrevious.set(key, look);
    // An entry opened to be marked read has been allowed for once it has left the list.
    const waiting = (mailCleared.get(key) || [])
      .filter((gone) => look.ids.includes(gone.id) && Date.now() - gone.since < MAIL_CLEAR_FORGET_MS);
    if (waiting.length) mailCleared.set(key, waiting);
    else mailCleared.delete(key);
  }
  const same = (x, y) => x.id === y.id && x.at === y.at && x.mark === y.mark;
  if (notes.some((note) => !known.some((old) => same(old, note)))) {
    const merged = [...known.filter((old) => !notes.some((note) => same(old, note))), ...notes];
    await api.storage.local.set({ mailSeen: merged.slice(-MAIL_SEEN_MAX) });
  }
  for (const item of toClear) openConversation(item, pairing);
  return { accounts: boxes.map((box) => box.feed.account).filter(Boolean), problem };
}

const mailClearing = new Map();   // entries whose conversation is open in a tab right now, by id

/**
 * Opens a conversation in Gmail in a tab in the background, so that Gmail
 * marks it read, and closes the tab once the conversation has left the list
 * of unread mail. The tab is not brought to the front. For an email that was
 * hidden behind an older one (`hidden`), its code is read in that tab.
 */
function openConversation(item, pairing) {
  const { key, note } = item;
  if (mailClearing.has(note.id) || (!item.hidden && mailClearing.size >= MAIL_CLEAR_AT_ONCE)) return;
  // An older email of the conversation may still be loading: this one's code is the one to offer.
  for (const other of mailClearing.values()) {
    if (item.hidden && other.key === key && other.note.mark === note.mark && other.note.at < note.at) other.overtaken = true;
  }
  mailClearing.set(note.id, item);
  // Noted before the tab opens: the look that sees it gone must allow for it.
  const others = (mailCleared.get(key) || []).filter((gone) => gone.id !== note.id);
  mailCleared.set(key, [...others, { id: note.id, mark: note.mark, since: Date.now() }]);
  useTab(item, pairing).finally(() => mailClearing.delete(note.id));
}

/** The text of one email, from the Gmail tab it was opened in, or null. */
async function emailInTab(tabId, id) {
  for (let i = 0; i < MAIL_READ_TRIES; i += 1) {
    await new Promise((resolve) => setTimeout(resolve, MAIL_READ_EVERY_MS));
    await api.tabs.get(tabId);   // throws once the user has closed the tab
    // Nobody answers until Gmail has loaded, and then not until it shows the email.
    const answer = await api.tabs.sendMessage(tabId, { type: 'mail-read', id }, { frameId: 0 }).catch(() => null);
    if (answer && typeof answer.text === 'string' && answer.text) return answer.text;
  }
  return null;
}

/** Reads the code of an email that Gmail's list did not show, and hands it over. */
async function takeHiddenCode(tabId, item, pairing) {
  const id = Mail.pageId(item.note.id);
  const words = id ? await emailInTab(tabId, id).catch(() => null) : null;
  // It can have been switched off in the meantime.
  if (!await mailSwitchedOn()) return;
  if (item.overtaken || (await takenEmails()).has(id)) return;
  const tell = (body) => call(pairing, '/api/mail', { method: 'POST', body: { messages: [], skipped: [], ...body } });
  if (words) {
    const text = [item.subject, words].filter(Boolean).join('\n');
    const answer = await tell({ messages: [{ from: item.from, text }] });
    if (answer.ok !== true) return;
    if (Array.isArray(answer.found) && answer.found[0] === true) {
      await codeTaken([id], item.index);
      return;
    }
  }
  await tell({ skipped: [{ from: item.from, reason: 'unread' }] });
}

/** An entry's time and words. They change when an email of its conversation is read. */
const faceOf = (at, words) => `${at}\n${words}`;
const listedFace = (entry) => faceOf(entry.at, [entry.subject, entry.summary].filter(Boolean).join('\n'));

async function useTab(item, pairing) {
  // The newest email first, then the older one whose words Gmail shows.
  const links = [item.link, item.olderLink].filter((address, i, all) => address && all.indexOf(address) === i);
  let tab = null;
  try {
    tab = await api.tabs.create({ url: links[0], active: false });
  } catch { /* told below */ }
  try {
    if (item.hidden) await takeHiddenCode(tab ? tab.id : null, item, pairing);
    let next = 0;
    let face = faceOf(item.note.at, item.text);
    let openedAt = 0;
    for (let check = 0; tab && check < MAIL_CLEAR_CHECKS; check += 1) {
      await new Promise((resolve) => setTimeout(resolve, MAIL_CLEAR_CHECK_MS));
      // Asked of the browser each time: it keeps the background script awake,
      // and says whether the user closed the tab.
      await api.tabs.get(tab.id);
      const box = await readMailbox(item.index);
      if (!box.feed) continue;
      const listed = box.feed.entries.find((entry) => entry.id === item.note.id);
      if (!listed) break;
      // Gmail lists the conversation differently once the email that was
      // opened is read. Then the next one is opened, or after a while anyway.
      const read = listedFace(listed) !== face;
      const last = next + 1 === links.length;
      if (last && read) break;
      if (!last && (read || check - openedAt >= MAIL_CLEAR_MOVE_ON)) {
        next += 1;
        face = listedFace(listed);
        openedAt = check + 1;
        await api.tabs.update(tab.id, { url: links[next] });
      }
    }
  } catch {
    // The tab was closed: the conversation stays as it was.
  } finally {
    if (tab && tab.id != null) await Promise.resolve(api.tabs.remove(tab.id)).catch(() => {});
  }
}

// --- Gmail's inbox page, open in the background while a code is expected ---

let emailsTaken = null;      // ids of the emails a code was taken from, as a promise of a Set
let inboxOpening = null;
let inboxWantedAt = 0;       // when a page last needed it
let inboxSince = 0;          // when the current stretch of needing it began
let inboxForCode = false;    // whether a code field, and not only a password field, is part of that stretch
let inboxTriedFor = 0;       // the stretch it was opened for: a tab the user closes is not opened again in it
let inboxGuard = null;

/**
 * The emails a code was taken from. Kept for as long as the browser runs, so
 * that a code is not offered a second time after this script was restarted.
 */
function takenEmails() {
  if (!emailsTaken) {
    emailsTaken = api.storage.session.get('mailTaken')
      .then(({ mailTaken }) => new Set(Array.isArray(mailTaken) ? mailTaken : []))
      .catch(() => new Set());
  }
  return emailsTaken;
}

/** Remembers the emails, and the account they came to: its inbox is the one to open next time. */
async function codeTaken(ids, index) {
  const taken = await takenEmails();
  ids.forEach((id) => taken.add(id));
  await api.storage.session.set({ mailTaken: [...taken].slice(-100) }).catch(() => {});
  const { mailIndex } = await api.storage.local.get('mailIndex');
  if (mailIndex !== index) await api.storage.local.set({ mailIndex: index });
}

async function openInbox() {
  const { inbox } = await api.storage.session.get('inbox');
  return inbox && typeof inbox.tabId === 'number' ? inbox : null;
}

/** A page needs codes: has Gmail's inbox page opened, unless it is open already. */
function wantInbox(codeField) {
  const now = Date.now();
  // A code field after a password field counts as new: the page left open on
  // the password may have used up the five minutes by the time the code is due.
  if (now - inboxWantedAt > INBOX_IDLE_MS || (codeField && !inboxForCode)) {
    inboxSince = now;
    inboxForCode = codeField;
  }
  inboxWantedAt = now;
  if (inboxOpening || inboxTriedFor === inboxSince) return;
  inboxOpening = bringInbox().catch(() => {}).finally(() => { inboxOpening = null; });
}

async function bringInbox() {
  if (mailLook) await mailLook;   // says whether the browser is signed in to Gmail
  if (mailProblem || !await mailSwitchedOn() || !await mailAllowed()) return;
  inboxTriedFor = inboxSince;
  const open = await openInbox();
  if (!open || !await api.tabs.get(open.tabId).catch(() => null)) {
    const { mailIndex } = await api.storage.local.get('mailIndex');
    const index = Number.isInteger(mailIndex) ? mailIndex : 0;
    const tab = await api.tabs.create({ url: `${MAIL_ORIGIN}/mail/u/${index}/#inbox`, active: false });
    await api.storage.session.set({ inbox: { tabId: tab.id, index } });
  }
  guardInbox();
}

/** Closes the inbox page once no page needs it. Asking about the tab also keeps this script awake until then. */
function guardInbox() {
  if (inboxGuard) return;
  inboxGuard = setInterval(async () => {
    const open = await openInbox().catch(() => null);
    const tab = open && await api.tabs.get(open.tabId).catch(() => null);
    const now = Date.now();
    const needed = now - Math.max(inboxWantedAt, STARTED_AT) < INBOX_IDLE_MS
      && now - Math.max(inboxSince, STARTED_AT) < INBOX_FOR_MS;
    if (!tab || !needed) await closeInbox();
  }, INBOX_CHECK_MS);
}

async function closeInbox() {
  clearInterval(inboxGuard);
  inboxGuard = null;
  const open = await openInbox().catch(() => null);
  if (!open) return;
  await api.storage.session.remove('inbox');
  const tab = await api.tabs.get(open.tabId).catch(() => null);
  // A tab the user has gone to is theirs now.
  if (tab && !tab.active) await Promise.resolve(api.tabs.remove(open.tabId)).catch(() => {});
}

/** Whether a message comes from the inbox page that was opened here. */
async function fromInbox(sender) {
  if (inboxOpening) await inboxOpening;
  const open = await openInbox();
  return open && sender.tab && sender.tab.id === open.tabId && sender.frameId === 0 ? open : null;
}

/** Emails that have just arrived, from the inbox page. Those with a code go to the companion. */
async function handleMailRows(message, sender) {
  const open = await fromInbox(sender);
  const pairing = await getPairing();
  if (!open || !pairing || !Array.isArray(message.rows) || !await mailSwitchedOn()) return { ok: false };
  const taken = await takenEmails();
  const now = Date.now() + mailClock;
  const rows = message.rows
    .filter((row) => row && typeof row.text === 'string' && /\p{Nd}/u.test(row.text) && !taken.has(row.id))
    .map((row) => ({ ...row, at: Mail.arrivedAt(row.id) }))
    .filter((row) => row.at != null && now - row.at < FRESH_MS && row.at - now < 60 * 1000)
    .sort((x, y) => x.at - y.at)   // the newest last, as they would have come in
    .slice(-20);
  if (!rows.length) return { ok: true };
  const answer = await call(pairing, '/api/mail', {
    method: 'POST',
    body: { messages: rows.map(({ from, text }) => ({ from: typeof from === 'string' ? from : '', text })), skipped: [] },
  });
  const found = Array.isArray(answer.found) ? answer.found : [];
  const codes = rows.filter((row, i) => found[i] === true);
  if (codes.length) await codeTaken(codes.map((row) => row.id), open.index);
  return { ok: answer.ok === true };
}

// A tab that was open when this script was last stopped is still looked after.
openInbox().then((open) => { if (open) guardInbox(); }, () => {});

function startLook(pairing) {
  if (!mailLook) {
    mailLookedAt = Date.now();
    mailLook = lookAtMail(pairing)
      .catch(() => ({ accounts: [], problem: 'unreachable' }))
      .finally(() => { mailLook = null; });
  }
  return mailLook;
}

/**
 * Looks again if it is time. Every page that waits for a code calls this once
 * a second; a sign-in form, which has no code field yet, every few seconds.
 */
function lookIfDue(pairing, codeField = true) {
  const now = Date.now();
  let every = MAIL_SLOW_MS;
  if (codeField) {
    if (now - mailWantedAt > 30000) mailWaitingSince = now;   // nobody was waiting: a new stretch begins
    mailWantedAt = now;
    every = now - mailWaitingSince < MAIL_QUICK_FOR_MS ? MAIL_QUICK_MS : MAIL_SLOW_MS;
  }
  if (!mailLook && now - mailLookedAt >= every) startLook(pairing);
  wantInbox(codeField);
}

/**
 * A page shows a password field. Many sites email the code as soon as the
 * password is sent, before the code field shows, and an email is only
 * trusted when the mailbox was looked at shortly before it arrived.
 */
async function handleSignIn() {
  const pairing = await getPairing();
  if (!pairing) return { ok: false, error: 'unpaired' };
  lookIfDue(pairing, false);
  return { ok: true };
}

/** Watches the mailbox for as long as a page waits for a code. Returns the way to stop. */
function watchMail(pairing) {
  lookIfDue(pairing);
  const timer = setInterval(() => lookIfDue(pairing), 1000);
  return () => clearInterval(timer);
}

/** For the popup: is it on, and does Gmail answer right now? */
async function handleMailStatus() {
  // Asked first: a look that began before the switch was turned off must not answer "on".
  if (!await mailSwitchedOn() || !await mailAllowed()) return { ok: true, on: false };
  const look = await startLook(await getPairing());
  return look ? { ok: true, on: true, ...look } : { ok: true, on: false };
}

async function handleMailSet(message) {
  await api.storage.local.set({ mail: { on: message.on === true } });
  if (message.on !== true) {
    mailAccounts = { count: MAIL_MAX_ACCOUNTS, at: 0 };
    mailPrevious.clear();
    mailCleared.clear();
    await closeInbox();
  }
  return { ok: true };
}

// --- messages -----------------------------------------------------------------

function isOwnPage(sender) {
  return typeof sender.url === 'string' && sender.url.startsWith(api.runtime.getURL(''));
}

async function handleMessage(message, sender) {
  if (!message || typeof message !== 'object' || sender.id !== api.runtime.id) return { ok: false };
  switch (message.type) {
    // From content scripts on web pages.
    case 'poll': return handlePoll(message);
    case 'sign-in': return handleSignIn();
    case 'mail-tab': return { ok: true, watch: !!await fromInbox(sender) };
    case 'mail-rows': return handleMailRows(message, sender);
    case 'used': return handleUsed(message);
    case 'pair-offer': return handlePairOffer(message, sender);
    // From the extension's own popup only.
    case 'status': return isOwnPage(sender) ? handleStatus() : { ok: false };
    case 'pair-link': return isOwnPage(sender) ? handlePairLink(message) : { ok: false };
    case 'mail-status': return isOwnPage(sender) ? handleMailStatus() : { ok: false };
    case 'mail-set': return isOwnPage(sender) ? handleMailSet(message) : { ok: false };
    case 'unpair':
      if (!isOwnPage(sender)) return { ok: false };
      await api.storage.local.remove('pairing');
      return { ok: true };
    default: return { ok: false };
  }
}

api.runtime.onMessage.addListener((message, sender, sendResponse) => {
  handleMessage(message, sender).then(sendResponse, () => sendResponse({ ok: false, error: 'internal' }));
  return true;   // the answer comes later
});

// --- right-click menu ----------------------------------------------------------

function createMenu() {
  if (!api.contextMenus) return;
  api.contextMenus.removeAll(() => {
    api.contextMenus.create({
      id: MENU_ID,
      title: 'Fill in the code from my phone',
      contexts: ['editable'],
    }, () => void api.runtime.lastError);
  });
}

api.runtime.onInstalled.addListener(createMenu);
api.runtime.onStartup.addListener(createMenu);

if (api.contextMenus) {
  api.contextMenus.onClicked.addListener(async (info, tab) => {
    if (info.menuItemId !== MENU_ID || !tab || tab.id == null) return;
    const options = info.frameId != null ? { frameId: info.frameId } : undefined;
    const tell = (message) => api.tabs.sendMessage(tab.id, message, options).catch(() => {});

    const pairing = await getPairing();
    if (!pairing) {
      tell({ type: 'notice', text: 'OTP Bridge is not connected yet. Click its toolbar icon to set it up.' });
      return;
    }
    const answer = await call(pairing, '/api/codes');
    if (!answer.ok) {
      tell({ type: 'notice', text: 'OTP Bridge is not running on this computer.' });
      return;
    }
    const recent = (answer.codes || []).filter((entry) => answer.now - entry.receivedAt < MENU_MAX_AGE_MS);
    const entry = recent.find((e) => !e.usedAt) || recent[0];
    if (!entry) {
      tell({ type: 'notice', text: 'No code has arrived from your phone in the last 10 minutes.' });
      return;
    }
    tell({ type: 'fill', mode: 'context', code: entry.code, id: entry.id });
  });
}
