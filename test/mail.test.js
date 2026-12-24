'use strict';

// Codes that arrive by email: reading Gmail's list of unread mail, and the
// part of the extension's background script that watches it.
//
// The list behaves as measured on a real mailbox: one entry for each
// conversation with unread mail, carrying the newest email's id and time and
// the oldest unread email's first lines, plus a count of those conversations.

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const { parseFeed, sortMail } = require('../extension/mail.js');

const EXTENSION = path.join(__dirname, '..', 'extension');
const NOW = Date.parse('2026-11-21T21:40:00Z');
const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;

let serial = 0;

/** One conversation in Gmail's list: the newest email's time, and the first lines Gmail shows for it. */
function entry({ subject, summary, from = 'GitHub', email = 'noreply@github.com', at = NOW - 20 * SECOND, number }) {
  serial += 1;
  const id = number || ((BigInt(at) << 20n) + BigInt(serial)).toString();   // Gmail builds ids from the time
  const time = new Date(at).toISOString().replace('.000', '');
  return `<entry>
<title>${subject}</title>
<summary>${summary}</summary>
<link rel="alternate" href="https://mail.google.com/mail/u/0?account_id=me@example.com&amp;message_id=${BigInt(id).toString(16)}&amp;view=conv&amp;extsrc=atom" type="text/html" />
<modified>${time}</modified>
<issued>${time}</issued>
<id>tag:gmail.google.com,2004:${id}</id>
<author>
<name>${from}</name>
<email>${email}</email>
</author>
</entry>`;
}

/** The list. `count` is Gmail's count of unread conversations, which can be more than the list shows. */
function feed(account, entries, count = entries.length) {
  return `<?xml version="1.0" encoding="UTF-8"?>
<feed version="0.3" xmlns="http://purl.org/atom/ns#">
<title>Gmail - Inbox for ${account}</title>
<tagline>New messages in your Gmail Inbox</tagline>
<fullcount>${count}</fullcount>
<link rel="alternate" href="https://mail.google.com/mail/u/0" type="text/html" />
<modified>2026-11-21T21:40:00Z</modified>
${entries.join('\n')}
</feed>`;
}

/** One look at a list, as the background script takes it. */
function look(xml, { now = NOW, known = [], previous, cleared } = {}) {
  return sortMail(parseFeed(xml), { now, maxAgeMs: 3 * MINUTE, known, previous, cleared });
}

const subjects = (items) => items.map((item) => (item.text || '').split('\n')[0] || item.from);

test('the list of unread mail is read into messages', () => {
  const parsed = parseFeed(feed('Me@Example.com', [
    entry({ number: '1700000000000000001', subject: 'Your sign-in code', summary: 'Use 482913 to sign in. It&#39;s valid for 10 minutes &amp; one use.' }),
    entry({ subject: 'Weekly &lt;digest&gt;', summary: '', from: '', email: 'news@example.com' }),
  ], 57));
  assert.equal(parsed.account, 'me@example.com');
  assert.equal(parsed.count, 57, 'the count is Gmail\'s, not the number of entries shown');
  assert.equal(parsed.entries.length, 2);
  assert.deepEqual(parsed.entries[0], {
    id: 'tag:gmail.google.com,2004:1700000000000000001',
    subject: 'Your sign-in code',
    summary: "Use 482913 to sign in. It's valid for 10 minutes & one use.",
    from: 'GitHub',
    at: NOW - 20 * SECOND,
    link: `https://mail.google.com/mail/u/0?account_id=me@example.com&message_id=${(1700000000000000001n).toString(16)}&view=conv&extsrc=atom`,
  });
  assert.equal(parsed.entries[1].subject, 'Weekly <digest>');
  assert.equal(parsed.entries[1].from, 'news@example.com', 'the address stands in for a missing name');
});

test('a conversation\'s link is kept only when it leads to Gmail itself, and always over https', () => {
  const linked = (href) => parseFeed(feed('me@example.com', [entry({ subject: 'Your code', summary: 'Use 482913.' })])
    .replace(/href="https:\/\/mail\.google\.com\/mail\/u\/0\?[^"]*"/, `href="${href}"`)).entries[0].link;
  assert.equal(linked('http://mail.google.com/mail?account_id=me@example.com&amp;message_id=18c2&amp;view=conv&amp;extsrc=atom'),
    'https://mail.google.com/mail?account_id=me@example.com&message_id=18c2&view=conv&extsrc=atom');
  for (const href of ['https://mail.google.com.example.net/mail', 'https://example.net/?https://mail.google.com/',
    'javascript:alert(1)', 'https://mail.google.com:8443/mail', 'https://someone@mail.google.com/mail', 'mail/u/0', '']) {
    assert.equal(linked(href), null, href);
  }
});

test('a page that is not the list is told apart from an empty mailbox', () => {
  assert.equal(parseFeed('<!doctype html><html><title>Sign in</title></html>'), null);
  assert.equal(parseFeed(''), null);
  assert.equal(parseFeed(undefined), null);
  assert.deepEqual(parseFeed(feed('me@example.com', [])), { account: 'me@example.com', count: 0, entries: [] });
});

test('an email that starts a conversation of its own, seen arriving, is passed on', () => {
  const old = entry({ subject: 'Old code', summary: 'Your code is 111111.', at: NOW - 2 * HOUR });
  const before = look(feed('me@example.com', [old]), { now: NOW - 4 * SECOND });
  assert.deepEqual([before.fresh, before.skipped], [[], []]);

  const after = look(feed('me@example.com', [
    entry({ subject: 'New code', summary: 'Your code is 482913.', at: NOW - 2 * SECOND }),
    entry({ subject: 'Hello', summary: 'Shall we meet tomorrow?', at: NOW - 2 * SECOND }),
    entry({ subject: 'Code 333333', summary: '', at: NOW + 30 * SECOND }),          // the clocks differ a little
    entry({ subject: 'رمز التحقق', summary: 'رمز التحقق الخاص بك هو ٤٨٢٩١٣', at: NOW - 1 * SECOND }),
    old,
  ]), { known: before.notes, previous: before.look });
  assert.deepEqual(subjects(after.fresh), ['New code', 'Code 333333', 'رمز التحقق']);
  assert.equal(after.fresh[0].text, 'New code\nYour code is 482913.');
  assert.equal(after.fresh[0].from, 'GitHub');
  assert.deepEqual(after.skipped, []);
  assert.equal(after.notes.length, 5, 'every entry is noted, passed on or not');
  assert.deepEqual(Object.keys(after.notes[0]).sort(), ['at', 'id', 'mark'], 'and no words of the mail are kept');

  // Looked at once, the same entries are not brought up again.
  const again = look(feed('me@example.com', []), { known: after.notes, previous: after.look });
  assert.deepEqual([again.fresh, again.skipped], [[], []]);
});

test('an email held up by an older one that was seen as the newest carries the older email\'s own address', () => {
  const words = { from: 'noreply', subject: 'Your Contoso sign-in code', summary: 'Use 906173 to sign in.' };
  const older = entry({ ...words, number: '1700000000000000001', at: NOW - 40 * MINUTE });
  const first = look(feed('me@example.com', [older]), { now: NOW - 5 * SECOND });
  const joined = feed('me@example.com', [entry({ ...words, number: '1700000000000000002', at: NOW - 2 * SECOND })]);
  const [held] = look(joined, { known: first.notes, previous: first.look }).skipped;
  assert.equal(held.reason, 'older');
  assert.match(held.link, new RegExp(`[?&]message_id=${(1700000000000000002n).toString(16)}&`), 'the list links to the newest email');
  assert.equal(held.olderLink, held.link.replace((1700000000000000002n).toString(16), (1700000000000000001n).toString(16)));

  // Never seen as the newest of its conversation: its address is not known.
  const [unknown] = look(joined, { known: [], previous: first.look }).skipped;
  assert.equal(unknown.reason, 'older');
  assert.equal(unknown.olderLink, null);
});

test('an email that joins a conversation with an older unread email is never read as the new one', () => {
  // What happened on 22 November 2026: a sign-in code was emailed at 16:54 and
  // left unread. At 02:12 the next one joined the same conversation. Gmail
  // gave the entry the new email's id and time and kept the old email's words.
  const arrived = Date.parse('2026-11-21T23:12:01Z');
  const words = { from: 'noreply', subject: 'Your Contoso sign-in code', summary: 'Use 906173 to sign in. It expires in 10 minutes.' };
  const others = Array.from({ length: 19 }, (_, i) => entry({ subject: `Newsletter ${i}`, summary: 'No numbers here', at: arrived - HOUR }));
  const afternoon = entry({ ...words, number: '1700000000000000001', at: Date.parse('2026-11-21T13:54:27Z') });
  const night = entry({ ...words, number: '1700000000000000002', at: arrived });

  // The extension was watching, and the afternoon's email was in the list.
  const before = look(feed('me@example.com', [...others, afternoon], 35), { now: arrived - 3 * SECOND });
  const seen = look(feed('me@example.com', [night, ...others], 35), { now: arrived + 5 * SECOND, known: before.notes, previous: before.look });
  assert.deepEqual(seen.fresh, [], 'the code from the afternoon is not offered');
  assert.deepEqual(seen.skipped.map((s) => [s.from, s.reason]), [['noreply', 'older']]);

  // The afternoon's email was further down than the 20 entries Gmail shows, so
  // its words were never seen. The count gives it away: a new entry, and not
  // one conversation more.
  const twenty = [...others, entry({ subject: 'One more', summary: 'No numbers', at: arrived - HOUR })];
  const blind = look(feed('me@example.com', twenty, 35), { now: arrived - 3 * SECOND });
  const hidden = look(feed('me@example.com', [night, ...others], 35), { now: arrived + 5 * SECOND, known: blind.notes, previous: blind.look });
  assert.deepEqual(hidden.fresh, []);
  assert.deepEqual(hidden.skipped.map((s) => s.reason), ['older']);

  // Had it started a conversation of its own, the count would be one higher.
  const own = look(feed('me@example.com', [night, ...others], 36), { now: arrived + 5 * SECOND, known: blind.notes, previous: blind.look });
  assert.deepEqual(subjects(own.fresh), ['Your Contoso sign-in code']);
});

test('mail that was there before anyone was watching is left alone', () => {
  const code = entry({ subject: 'Your code', summary: 'Use 482913 to sign in.', at: NOW - 10 * SECOND });

  // The first look of all: nothing to compare it with.
  const first = look(feed('me@example.com', [code]));
  assert.deepEqual(first.fresh, []);
  assert.deepEqual(first.skipped.map((s) => s.reason), ['early']);

  // The last look was too long ago to say anything about now.
  const stale = look(feed('me@example.com', []), { now: NOW - 2 * MINUTE });
  const later = look(feed('me@example.com', [code]), { known: stale.notes, previous: stale.look });
  assert.deepEqual(later.skipped.map((s) => s.reason), ['early']);

  // It arrived before the last look and was not in the list then (it was read, and is unread again).
  const recent = look(feed('me@example.com', []), { now: NOW - 4 * SECOND });
  const back = look(feed('me@example.com', [code]), { known: recent.notes, previous: recent.look });
  assert.deepEqual(back.skipped.map((s) => s.reason), ['early']);
});

test('when the count does not add up, nothing that arrived in that moment is trusted', () => {
  const before = look(feed('me@example.com', [], 12), { now: NOW - 4 * SECOND });
  // Two new entries, but only one conversation more: one of them joined an
  // unread conversation, and there is no telling which.
  const after = look(feed('me@example.com', [
    entry({ subject: 'Your code', summary: 'Use 482913 to sign in.', at: NOW - 2 * SECOND }),
    entry({ subject: 'Your other code', summary: 'Use 271828 to sign in.', at: NOW - 1 * SECOND }),
  ], 13), { known: before.notes, previous: before.look });
  assert.deepEqual(after.fresh, []);
  assert.deepEqual(after.skipped.map((s) => s.reason), ['older', 'older']);

  // A list without a count cannot be checked either.
  const uncounted = feed('me@example.com', [entry({ subject: 'Your code', summary: 'Use 482913.', at: NOW - 2 * SECOND })])
    .replace(/<fullcount>\d+<\/fullcount>/, '');
  assert.deepEqual(look(uncounted, { known: before.notes, previous: before.look }).fresh, []);
});

test('an entry whose words change later is not taken for new mail', () => {
  // Two unread emails in one conversation; the list shows the first one's
  // words. Then the first is opened, and the list shows the second one's.
  const at = NOW - 30 * SECOND;
  const stuck = entry({ number: '1700000000000000002', subject: 'Your code', summary: 'Use 111111 to sign in.', at });
  const moved = entry({ number: '1700000000000000002', subject: 'Your code', summary: 'Use 333333 to sign in.', at });
  const before = look(feed('me@example.com', [stuck]), { now: NOW - 4 * SECOND });
  const after = look(feed('me@example.com', [moved]), { known: before.notes, previous: before.look });
  assert.deepEqual(after.fresh, [], 'which email these words belong to cannot be known');
  assert.deepEqual(after.skipped.map((s) => s.reason), ['changed']);
});

test('once a conversation the extension had marked read has left the list, the count allows for it', () => {
  // Gmail shows 20 conversations of the 35 that are unread.
  const others = Array.from({ length: 19 }, (_, i) => entry({ subject: `Newsletter ${i}`, summary: 'No numbers here', at: NOW - HOUR }));
  const twentieth = entry({ subject: 'Older newsletter', summary: 'No numbers here either', at: NOW - 2 * HOUR });
  const words = { from: 'noreply', subject: 'Your Contoso sign-in code' };
  const first = entry({ ...words, summary: 'Use 906173 to sign in.', at: NOW - 10 * SECOND });
  const before = look(feed('me@example.com', [...others, twentieth], 35), { now: NOW - 14 * SECOND });
  const seen = look(feed('me@example.com', [first, ...others], 36), { now: NOW - 9 * SECOND, known: before.notes, previous: before.look });
  assert.deepEqual(subjects(seen.fresh), ['Your Contoso sign-in code']);
  assert.match(seen.fresh[0].link, /^https:\/\/mail\.google\.com\//, 'it comes with the way to open its conversation');

  const known = [...before.notes, ...seen.notes];
  const cleared = [{ id: seen.fresh[0].note.id, mark: seen.fresh[0].note.mark }];
  const next = (list, options = {}) => look(list, { now: NOW + 5 * SECOND, known, previous: seen.look, ...options });

  // Gmail has marked the conversation read, and the next code joins it. With
  // nothing unread in front of it, the list shows the new email's own words.
  const own = feed('me@example.com', [entry({ ...words, summary: 'Use 271828 to sign in.', at: NOW }), ...others], 36);
  assert.deepEqual(next(own, { cleared }).fresh.map((item) => item.text), ['Your Contoso sign-in code\nUse 271828 to sign in.']);
  // Not knowing it had the conversation marked read, the count would not add up.
  assert.deepEqual(next(own).skipped.map((item) => item.reason), ['older']);

  // Gmail has marked it read, and another service's code begins a conversation.
  const other = feed('me@example.com', [entry({ from: 'Fabrikam', subject: 'Your Fabrikam code', summary: 'Use 314159 to sign in.', at: NOW }), ...others], 36);
  assert.deepEqual(subjects(next(other, { cleared }).fresh), ['Your Fabrikam code']);

  // Not yet marked read when the next code joined: the conversation is still
  // listed, under a new id and its old words. It has not left.
  const joined = feed('me@example.com', [entry({ ...words, summary: 'Use 906173 to sign in.', at: NOW }), ...others], 36);
  assert.deepEqual(next(joined, { cleared }).skipped.map((item) => item.reason), ['older']);
});

test('conversations that move up into the list when others leave it are not taken for new mail', () => {
  const others = Array.from({ length: 18 }, (_, i) => entry({ subject: `Newsletter ${i}`, summary: 'No numbers here', at: NOW - HOUR }));
  const below = entry({ subject: 'Older newsletter', summary: 'No numbers here either', at: NOW - 2 * HOUR });
  const one = entry({ from: 'Fabrikam', subject: 'Your Fabrikam code', summary: 'Use 314159 to sign in.', at: NOW - 20 * SECOND });
  const two = entry({ from: 'Northwind', subject: 'Your Northwind code', summary: 'Use 482913 to sign in.', at: NOW - 20 * SECOND });
  const before = look(feed('me@example.com', [one, two, ...others], 37), { now: NOW - 4 * SECOND });
  const cleared = before.notes.slice(0, 2).map(({ id, mark }) => ({ id, mark }));   // Fabrikam's and Northwind's

  // Both were marked read, which let an older conversation up into the 20, and a new code arrived.
  const code = entry({ from: 'Contoso', subject: 'Your Contoso code', summary: 'Use 271828 to sign in.', at: NOW - 1 * SECOND });
  const after = look(feed('me@example.com', [code, ...others, below], 36), { known: before.notes, previous: before.look, cleared });
  assert.deepEqual(subjects(after.fresh), ['Your Contoso code']);
  assert.deepEqual(after.skipped, [], 'the older conversation is not new mail, and has no code in it');
});

// --- the background script, with the browser played by stand-ins ---------------

const PAIRING = { baseUrl: 'http://127.0.0.1:4812', token: 'k'.repeat(32) };

// Pages still waiting for the companion's answer. Each test answers the pages it
// starts: one left waiting keeps the extension watching, and this file running,
// long after the last test (it once held up a CI job for six hours).
const waitingPages = new Set();

/**
 * Loads the extension's background script the way the browser does, with
 * stand-ins for the browser, Gmail and the companion.
 */
function loadBackground({ mailOn = true, allowed = true, mailboxes = {}, companionUp = true, tabs = false, session = {} } = {}) {
  const world = {
    clock: NOW,
    storage: { pairing: PAIRING, ...(mailOn == null ? {} : { mail: { on: mailOn } }) },
    session,                // what is kept for as long as the browser runs
    allowed,
    mailboxes,              // account number -> the list's text, or a status number
    companionUp,
    gmailRequests: [],
    posted: [],             // what reached the companion as mail
    tabs: [],               // tabs the extension opened to read or mark an email, and whether they are still open
    inboxTabs: [],          // the same for Gmail's inbox page
    onTabOpened: null,      // what Gmail does when a conversation is opened in one
    emails: {},             // an email's id in hex -> its text, as a Gmail tab shows it
    asksInTabs: 0,
    releaseCodes: null,
    listener: null,
  };

  async function fakeFetch(url, options = {}) {
    const address = new URL(url);
    if (address.origin === 'https://mail.google.com') {
      world.gmailRequests.push({ path: address.pathname, credentials: options.credentials });
      if (world.gmailGate) await world.gmailGate;   // Gmail takes its time, for as long as a test wants
      const number = Number(/\/mail\/u\/(\d+)\/feed\/atom$/.exec(address.pathname)[1]);
      const box = world.mailboxes[number];
      const status = typeof box === 'number' ? box : box === undefined ? 404 : 200;
      return {
        status,
        ok: status === 200,
        headers: { get: (name) => (name.toLowerCase() === 'date' ? new Date(world.clock).toUTCString() : null) },
        text: async () => (typeof box === 'string' ? box : ''),
      };
    }
    assert.equal(address.origin, PAIRING.baseUrl);
    assert.equal(options.headers.Authorization, `Bearer ${PAIRING.token}`);
    const json = (data) => ({ status: 200, ok: true, json: async () => data });
    if (address.pathname === '/api/mail') {
      if (!world.companionUp) throw new TypeError('Failed to fetch');
      const body = JSON.parse(options.body);
      world.posted.push(body);
      // The companion's parser, played by a six-digit number.
      const hasCode = (text) => typeof text === 'string' && /\d{6}/.test(text);
      const found = body.messages.map((m) => hasCode(m.text));
      return json({
        ok: true,
        codes: found.filter(Boolean).length,
        found,
        skippedFound: body.skipped.map((m) => m.reason === 'older' && hasCode(m.text)),
      });
    }
    if (address.pathname === '/api/codes') {
      // A page waiting for a code: the companion answers when the test lets it.
      const page = {};
      waitingPages.add(page);
      await new Promise((resolve) => { world.releaseCodes = resolve; });
      waitingPages.delete(page);
      return json({ ok: true, rev: 1, now: world.clock, codes: [] });
    }
    throw new Error(`unexpected request to ${url}`);
  }

  const area = (values) => ({
    async get(key) { return key in values ? { [key]: values[key] } : {}; },
    async set(given) { Object.assign(values, JSON.parse(JSON.stringify(given))); },
    async remove(key) { delete values[key]; },
  });
  const event = { addListener() {} };
  const chrome = {
    runtime: {
      id: 'otp-bridge-extension',
      getManifest: () => ({ version: '1.0.0' }),
      getURL: (file) => `chrome-extension://otp-bridge-extension/${file}`,
      onMessage: { addListener(listener) { world.listener = listener; } },
      onInstalled: event,
      onStartup: event,
    },
    storage: { local: area(world.storage), session: area(world.session) },
    permissions: {
      async contains(wanted) {
        assert.deepEqual([...wanted.origins], ['https://mail.google.com/*']);
        return world.allowed;
      },
    },
  };
  if (tabs) {
    const find = (id) => {
      const tab = [...world.tabs, ...world.inboxTabs].find((t) => t.id === id && t.open);
      if (!tab) throw new Error(`No tab with id: ${id}.`);
      return tab;
    };
    chrome.tabs = {
      async create({ url, active }) {
        const inbox = url.endsWith('/#inbox');
        const list = inbox ? world.inboxTabs : world.tabs;
        const tab = { id: (inbox ? 100 : 0) + list.length + 1, url, visited: [url], active, open: true };
        list.push(tab);
        if (inbox) return { id: tab.id };
        if (world.onTabOpened) world.onTabOpened(tab, url);
        return { id: tab.id };
      },
      async update(id, { url }) {
        const tab = find(id);
        tab.url = url;
        tab.visited.push(url);
        if (world.onTabOpened) world.onTabOpened(tab, url);
        return { id: tab.id };
      },
      async get(id) { return { id: find(id).id, active: find(id).active }; },
      // The extension's script in the Gmail tab. It is not there at first, while Gmail loads.
      async sendMessage(id, message, options) {
        const tab = find(id);
        assert.equal(message.type, 'mail-read');
        assert.equal(options.frameId, 0);
        world.asksInTabs += 1;
        tab.asked = (tab.asked || 0) + 1;
        if (tab.asked === 1) throw new Error('Could not establish connection. Receiving end does not exist.');
        const shown = tab.url.includes(`message_id=${message.id}&`) && message.id in world.emails;
        return { text: shown ? world.emails[message.id] : null };
      },
      async remove(id) { find(id).open = false; },
    };
  }

  const context = vm.createContext({
    chrome,
    navigator: { userAgent: 'Mozilla/5.0 Chrome/130.0.0.0' },
    fetch: fakeFetch,
    URL,
    AbortController,
    setTimeout,
    clearTimeout,
    // The watching ticks once a second for as long as a page waits. A test that
    // fails before its page stops waiting must not keep this file running.
    setInterval: (...args) => setInterval(...args).unref(),
    clearInterval,
    console,
  });
  context.importScripts = (file) => {
    vm.runInContext(fs.readFileSync(path.join(EXTENSION, file), 'utf8'), context, { filename: file });
  };
  vm.runInContext('Date.now = () => __clock();', Object.assign(context, { __clock: () => world.clock }));
  vm.runInContext(fs.readFileSync(path.join(EXTENSION, 'background.js'), 'utf8'), context, { filename: 'background.js' });

  /** A message to the background script, from a web page or from the extension's own popup. */
  world.send = (message, { ownPage = false, tabId = 7, frameId = 0 } = {}) => new Promise((resolve) => {
    const sender = {
      id: chrome.runtime.id,
      frameId,
      tab: ownPage ? undefined : { id: tabId },
      url: ownPage ? chrome.runtime.getURL('popup.html') : 'https://shop.example/sign-in',
    };
    // Answers are made inside the stand-in browser; copied, they compare like any other object.
    world.listener(message, sender, (answer) => resolve(JSON.parse(JSON.stringify(answer))));
  });
  /** Lets everything that can happen without the clock moving happen. */
  world.settle = async () => {
    for (let i = 0; i < 25; i += 1) await new Promise((resolve) => setImmediate(resolve));
  };
  /** A page shows a code field and waits; returns once the mailbox has been looked at. */
  world.pageWaits = async () => {
    const answer = world.send({ type: 'poll', rev: 1, wait: 20 });
    await world.settle();
    return async () => {
      world.releaseCodes();
      assert.equal((await answer).ok, true);
    };
  };
  /** One look at the mailbox by a waiting page, a few seconds after the last. */
  world.look = async () => {
    world.clock += 5 * SECOND;
    await (await world.pageWaits())();
  };
  return world;
}

/** A code email that has just arrived, by the stand-in clock. */
const codeMail = (world, words = {}) => entry({
  subject: 'Your sign-in code', summary: 'Use 482913 to sign in.', at: world.clock + 3 * SECOND, ...words,
});

test('while a page waits for a code, mail that arrives goes to the companion, once', async () => {
  const world = loadBackground({ mailboxes: { 0: feed('me@example.com', []) } });
  await world.look();
  assert.deepEqual(world.gmailRequests[0], { path: '/mail/u/0/feed/atom', credentials: 'include' });
  assert.deepEqual(world.posted, [], 'an empty mailbox gives nothing to pass on');

  world.mailboxes[0] = feed('me@example.com', [codeMail(world)]);
  await world.look();
  assert.deepEqual(world.posted, [{ messages: [{ from: 'GitHub', text: 'Your sign-in code\nUse 482913 to sign in.' }], skipped: [] }]);

  // The same mail is still unread a few seconds later. It is not passed on again.
  await world.look();
  assert.equal(world.posted.length, 1);
});

test('the mailbox is not read more often than every few seconds', async () => {
  const world = loadBackground({ mailboxes: { 0: feed('me@example.com', []) } });
  let done = await world.pageWaits();
  const first = world.gmailRequests.length;
  await done();
  world.clock += 1000;
  done = await world.pageWaits();
  assert.equal(world.gmailRequests.length, first, 'one second later is too soon');
  await done();
});

test('with the switch off, or without the browser\'s permission, Gmail is never asked', async () => {
  for (const options of [{ mailOn: false }, { mailOn: null }, { allowed: false }]) {
    const world = loadBackground({ ...options, mailboxes: { 0: feed('me@example.com', []) } });
    await world.look();
    world.mailboxes[0] = feed('me@example.com', [codeMail(world)]);
    await world.look();
    assert.deepEqual(world.gmailRequests, []);
    assert.deepEqual(world.posted, []);
    assert.deepEqual(await world.send({ type: 'mail-status' }, { ownPage: true }), { ok: true, on: false });
  }
});

test('turning the switch off stops the watching at once, even for a page that is still waiting', async () => {
  const world = loadBackground({ mailboxes: { 0: feed('me@example.com', []) } });
  const done = await world.pageWaits();
  const before = world.gmailRequests.length;
  assert.ok(before > 0);

  await world.send({ type: 'mail-set', on: false }, { ownPage: true });
  world.clock += 5000;
  world.mailboxes[0] = feed('me@example.com', [codeMail(world)]);
  await new Promise((resolve) => setTimeout(resolve, 1200));   // the waiting page's next tick
  await world.settle();
  assert.equal(world.gmailRequests.length, before);
  assert.deepEqual(world.posted, []);
  await done();
});

test('turned off while the mailbox is being looked at, the popup is told that it is off', async () => {
  const world = loadBackground({ mailboxes: { 0: feed('me@example.com', []) } });
  let letGmailAnswer;
  world.gmailGate = new Promise((resolve) => { letGmailAnswer = resolve; });
  const waiting = world.send({ type: 'poll', rev: 1, wait: 20 });   // a page waits, and its look is held up by Gmail
  await world.settle();
  assert.equal(world.gmailRequests.length, 1);

  await world.send({ type: 'mail-set', on: false }, { ownPage: true });
  const status = world.send({ type: 'mail-status' }, { ownPage: true });
  await world.settle();
  letGmailAnswer();
  assert.deepEqual(await status, { ok: true, on: false });

  await world.settle();
  world.releaseCodes();
  assert.equal((await waiting).ok, true);
});

test('mail that could not be handed over is tried again', async () => {
  const world = loadBackground({ companionUp: false, mailboxes: { 0: feed('me@example.com', []) } });
  await world.look();
  world.mailboxes[0] = feed('me@example.com', [codeMail(world)]);
  await world.look();
  assert.deepEqual(world.posted, []);

  world.companionUp = true;
  await world.look();
  assert.equal(world.posted.length, 1);
  assert.equal(world.posted[0].messages.length, 1);
});

test('a new email in a conversation with an older unread one: no code is offered, and the companion is told why, once', async () => {
  const words = { from: 'noreply', subject: 'Your Contoso sign-in code', summary: 'Use 906173 to sign in.' };
  const world = loadBackground({ mailboxes: { 0: feed('me@example.com', [entry({ ...words, at: NOW - 9 * HOUR })]) } });
  await world.look();

  // The next one joins the conversation: a new id and time, the old words, and no conversation more.
  world.mailboxes[0] = feed('me@example.com', [codeMail(world, words)]);
  await world.look();
  // The words that Gmail shows go along, so the companion can say whether they hold a code.
  assert.deepEqual(world.posted, [{ messages: [], skipped: [{ from: 'noreply', reason: 'older', text: 'Your Contoso sign-in code\nUse 906173 to sign in.' }] }]);

  await world.look();
  assert.equal(world.posted.length, 1, 'said once, not at every look');
});

test('a sign-in form has the mailbox looked at now and then, so a code emailed before the code field shows is read', async () => {
  const world = loadBackground({ mailboxes: { 0: feed('me@example.com', [], 1) } });
  const looks = () => world.gmailRequests.filter((r) => r.path === '/mail/u/0/feed/atom').length;
  const signIn = async () => {
    assert.deepEqual(await world.send({ type: 'sign-in' }), { ok: true });
    await world.settle();
  };
  await signIn();
  assert.equal(looks(), 1, 'looked at as soon as the form shows');
  world.clock += 5 * SECOND;
  await signIn();
  assert.equal(looks(), 1, 'not every few seconds, as for a code field');
  world.clock += 11 * SECOND;
  await signIn();
  assert.equal(looks(), 2);
  assert.deepEqual(world.posted, []);

  // The password is sent. The site emails the code at once, and the code
  // field shows a moment later.
  world.mailboxes[0] = feed('me@example.com', [codeMail(world)], 2);
  await world.look();
  assert.deepEqual(world.posted, [{ messages: [{ from: 'GitHub', text: 'Your sign-in code\nUse 482913 to sign in.' }], skipped: [] }]);
});

test('a sign-in form without the switch on, or before the extension is connected, leaves Gmail alone', async () => {
  const off = loadBackground({ mailOn: false, mailboxes: { 0: feed('me@example.com', []) } });
  await off.send({ type: 'sign-in' });
  await off.settle();
  assert.deepEqual(off.gmailRequests, []);

  const unpaired = loadBackground({ mailboxes: { 0: feed('me@example.com', []) } });
  delete unpaired.storage.pairing;
  assert.deepEqual(await unpaired.send({ type: 'sign-in' }), { ok: false, error: 'unpaired' });
  await unpaired.settle();
  assert.deepEqual(unpaired.gmailRequests, []);
});

test('mail that was already there when the watching began is not trusted', async () => {
  const world = loadBackground();
  world.mailboxes[0] = feed('me@example.com', [codeMail(world)]);
  await world.look();
  assert.deepEqual(world.posted, [{ messages: [], skipped: [{ from: 'GitHub', reason: 'early' }] }]);
});

test('every signed-in account is read, and the popup is told which', async () => {
  const world = loadBackground({
    mailboxes: {
      0: feed('me@example.com', []),
      1: feed('work@example.com', []),
      2: feed('me@example.com', []),          // past the last account, the first one again
      3: feed('never@example.com', []),
    },
  });
  const status = await world.send({ type: 'mail-status' }, { ownPage: true });
  assert.deepEqual(status, { ok: true, on: true, accounts: ['me@example.com', 'work@example.com'], problem: null });
  assert.deepEqual(world.gmailRequests.map((r) => r.path), ['/mail/u/0/feed/atom', '/mail/u/1/feed/atom', '/mail/u/2/feed/atom']);

  // Mail for the second account is passed on like any other.
  world.mailboxes[1] = feed('work@example.com', [codeMail(world)]);
  world.gmailRequests.length = 0;
  await world.look();
  assert.equal(world.posted.length, 1);
  assert.equal(world.posted[0].messages.length, 1);
  // The number of accounts is remembered for a while, so only those are asked.
  assert.deepEqual(world.gmailRequests.map((r) => r.path), ['/mail/u/0/feed/atom', '/mail/u/1/feed/atom']);
});

test('a browser that is not signed in to Gmail is reported as such', async () => {
  for (const mailbox of [401, '<!doctype html><html><title>Sign in - Google Accounts</title></html>']) {
    const world = loadBackground({ mailboxes: { 0: mailbox } });
    const status = await world.send({ type: 'mail-status' }, { ownPage: true });
    assert.deepEqual(status, { ok: true, on: true, accounts: [], problem: 'signed-out' });
  }
});

test('only the extension\'s own popup can ask about Gmail or switch it', async () => {
  const world = loadBackground({ mailOn: false, mailboxes: { 0: feed('me@example.com', []) } });
  assert.deepEqual(await world.send({ type: 'mail-set', on: true }), { ok: false });
  assert.deepEqual(await world.send({ type: 'mail-status' }), { ok: false });
  assert.equal(world.storage.mail.on, false);

  assert.deepEqual(await world.send({ type: 'mail-set', on: true }, { ownPage: true }), { ok: true });
  assert.equal(world.storage.mail.on, true);
  assert.equal((await world.send({ type: 'mail-status' }, { ownPage: true })).on, true);
});

/** Waits, by the real clock, until something is true. */
async function until(check, what, ms = 6000) {
  const end = Date.now() + ms;
  while (!check()) {
    if (Date.now() > end) assert.fail(`still waiting: ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
}

test('a conversation a code was taken from is opened in a tab in the background, and the tab is closed once Gmail has marked it read', async () => {
  const words = { from: 'noreply', subject: 'Your Contoso sign-in code' };
  const world = loadBackground({ tabs: true, mailboxes: { 0: feed('me@example.com', [], 4) } });
  await world.look();

  world.mailboxes[0] = feed('me@example.com', [codeMail(world, { ...words, summary: 'Use 906173 to sign in.' })], 5);
  // Opening a conversation in Gmail marks it read, and it leaves the list.
  world.onTabOpened = () => { world.mailboxes[0] = feed('me@example.com', [], 4); };
  await world.look();
  assert.deepEqual(world.posted[0].messages.map((m) => m.text), ['Your Contoso sign-in code\nUse 906173 to sign in.']);
  assert.equal(world.tabs.length, 1);
  assert.match(world.tabs[0].url, /^https:\/\/mail\.google\.com\/mail\/u\/0\?account_id=me@example\.com&message_id=[0-9a-f]+&view=conv&extsrc=atom$/);
  assert.equal(world.tabs[0].active, false, 'the tab is not brought to the front');
  await until(() => !world.tabs[0].open, 'the tab to be closed');

  // The next code joins the conversation. Nothing in it is unread now, so
  // Gmail lists it under its own words, and it is passed on.
  world.mailboxes[0] = feed('me@example.com', [codeMail(world, { ...words, summary: 'Use 271828 to sign in.' })], 5);
  await world.look();
  assert.equal(world.posted.length, 2);
  assert.deepEqual(world.posted[1], { messages: [{ from: 'noreply', text: 'Your Contoso sign-in code\nUse 271828 to sign in.' }], skipped: [] });
  await until(() => world.tabs.length === 2 && !world.tabs[1].open, 'the second tab to be closed');
});

test('an email hidden behind an older unread code is opened, and its own code is handed over', async () => {
  const words = { from: 'noreply', subject: 'Your Contoso sign-in code', summary: 'Use 906173 to sign in.' };
  const world = loadBackground({ tabs: true, mailboxes: { 0: feed('me@example.com', [entry({ ...words, at: NOW - 9 * HOUR })], 3) } });
  await world.look();

  // This morning's code was never opened. The next one joins its conversation.
  world.mailboxes[0] = feed('me@example.com', [codeMail(world, { ...words, number: '1700000000000000002' })], 3);
  world.emails[(1700000000000000002n).toString(16)] = 'Your sign-in code\n\n577215\n\nExpires in 10 minutes';
  world.onTabOpened = () => { world.mailboxes[0] = feed('me@example.com', [], 2); };
  await world.look();
  assert.deepEqual(world.posted[0].messages, [], 'the morning\'s code is not offered');
  assert.deepEqual(world.posted[0].skipped.map((s) => s.reason), ['older']);
  assert.equal(world.tabs.length, 1);
  assert.equal(world.tabs[0].active, false, 'the tab is not brought to the front');
  await until(() => world.posted.length === 2, 'the new code to be handed over');
  assert.deepEqual(world.posted[1], {
    messages: [{ from: 'noreply', text: 'Your Contoso sign-in code\nYour sign-in code\n\n577215\n\nExpires in 10 minutes' }],
    skipped: [],
  });
  await until(() => !world.tabs[0].open, 'the tab to be closed');

  world.mailboxes[0] = feed('me@example.com', [codeMail(world, { ...words, summary: 'Use 271828 to sign in.' })], 3);
  await world.look();
  assert.equal(world.posted.length, 3, 'nothing more was said about the first one');
  assert.deepEqual(world.posted[2].messages.map((m) => m.text), ['Your Contoso sign-in code\nUse 271828 to sign in.']);
  await until(() => world.tabs.length === 2 && !world.tabs[1].open, 'the second tab to be closed');
});

/** A mailbox with this morning's unread code, and a new one that has just joined its conversation. */
async function hiddenCode() {
  const words = { from: 'noreply', subject: 'Your Contoso sign-in code', summary: 'Use 906173 to sign in.' };
  const world = loadBackground({ tabs: true, mailboxes: { 0: feed('me@example.com', [entry({ ...words, at: NOW - 9 * HOUR })], 3) } });
  await world.look();
  world.arrive = (number) => {
    world.mailboxes[0] = feed('me@example.com', [codeMail(world, { ...words, number: String(number) })], 3);
  };
  world.arrive(1700000000000000002n);
  return world;
}

test('when the new email cannot be read, or has no code in it, the companion is told', async () => {
  const closed = await hiddenCode();
  closed.onTabOpened = (tab) => { tab.open = false; };   // the user closes the tab at once
  await closed.look();
  await until(() => closed.posted.length === 2, 'the companion to be told');
  assert.deepEqual(closed.posted[1], { messages: [], skipped: [{ from: 'noreply', reason: 'unread' }] });

  const noCode = await hiddenCode();
  noCode.emails[(1700000000000000002n).toString(16)] = 'Your password was changed.';
  noCode.onTabOpened = () => { noCode.mailboxes[0] = feed('me@example.com', [], 2); };
  await noCode.look();
  await until(() => noCode.posted.length === 3, 'the companion to be told');
  assert.equal(noCode.posted[1].messages.length, 1);
  assert.deepEqual(noCode.posted[2], { messages: [], skipped: [{ from: 'noreply', reason: 'unread' }] });
  await until(() => !noCode.tabs[0].open, 'the tab to be closed');
});

test('switched off while the new email is being opened, nothing of it is handed over', async () => {
  const world = await hiddenCode();
  await world.look();
  assert.equal(world.tabs.length, 1);
  await world.send({ type: 'mail-set', on: false }, { ownPage: true });
  world.emails[(1700000000000000002n).toString(16)] = 'Your code is 577215';
  world.mailboxes[0] = feed('me@example.com', [], 2);
  await until(() => !world.tabs[0].open, 'the tab to be closed');
  assert.equal(world.posted.length, 1, 'only what was said before it was switched off');
});

test('two new codes one after the other: the first does not come in after the second', async () => {
  const world = await hiddenCode();
  await world.look();
  world.arrive(1700000000000000003n);   // asked for again before the first was read
  await world.look();
  assert.equal(world.tabs.length, 2);
  // Gmail shows the second one first.
  world.emails[(1700000000000000003n).toString(16)] = 'Your code is 271828';
  await until(() => world.posted.some((p) => p.messages.length), 'the second code to be handed over');
  world.mailboxes[0] = feed('me@example.com', [], 2);
  await until(() => !world.tabs[1].open, 'the second tab to be closed');
  world.emails[(1700000000000000002n).toString(16)] = 'Your code is 577215';
  await until(() => !world.tabs[0].open, 'the first tab to be closed');
  assert.deepEqual(world.posted.flatMap((p) => p.messages.map((m) => m.text)), ['Your Contoso sign-in code\nYour code is 271828']);
});

test('with Conversation view off, the newest email is opened first and then the older code, so the whole conversation is read', async () => {
  // What happened on 26 November 2026: a code that nobody took stayed unread.
  // The next code joined its conversation. Gmail, with Conversation view off,
  // marks only the email that is opened, and the list links to the newest.
  const words = { from: 'noreply', subject: 'Your Contoso sign-in code' };
  const emails = [
    { number: '1700000000000000001', summary: 'Use 906173 to sign in.', at: NOW - 30 * MINUTE },
    { number: '1700000000000000002', summary: 'Use 271828 to sign in.', at: NOW + 8 * SECOND },
  ];
  const read = new Set();
  let arrived = 1;
  const gmail = () => {
    const unread = emails.slice(0, arrived).filter((email) => !read.has(email.number));
    const newest = emails[arrived - 1];
    // The newest email's id, the newest unread one's time, the oldest unread one's words.
    world.mailboxes[0] = unread.length
      ? feed('me@example.com', [entry({ ...words, number: newest.number, at: unread.at(-1).at, summary: unread[0].summary })], 3)
      : feed('me@example.com', [], 2);
  };
  const world = loadBackground({ tabs: true });
  gmail();
  await world.look();
  assert.deepEqual(world.posted, [], 'the first code is too old to offer; it is only noted');

  arrived = 2;
  gmail();
  world.emails[(1700000000000000002n).toString(16)] = 'Use 271828 to sign in.';
  world.onTabOpened = (tab, url) => {
    read.add(BigInt(`0x${/[?&]message_id=([0-9a-f]+)/.exec(url)[1]}`).toString());
    gmail();
  };
  await world.look();
  assert.deepEqual(world.posted[0].skipped.map((s) => s.reason), ['older']);
  assert.equal(world.tabs.length, 1, 'one tab for the conversation');
  await until(() => world.posted.length === 2, 'the new code to be handed over');
  assert.deepEqual(world.posted[1].messages.map((m) => m.text), ['Your Contoso sign-in code\nUse 271828 to sign in.']);
  await world.look();   // the new one is read by now, and the older one is what Gmail lists
  await until(() => !world.tabs[0].open, 'the tab to be closed', 9000);
  assert.equal(world.posted.length, 2, 'the older code is neither offered nor reported again');
  const opened = world.tabs[0].visited.map((url) => /[?&]message_id=([0-9a-f]+)/.exec(url)[1]);
  assert.deepEqual(opened, [(1700000000000000002n).toString(16), (1700000000000000001n).toString(16)], 'the newest email first, then the older one');
  assert.deepEqual([...read], ['1700000000000000002', '1700000000000000001']);

  // Nothing in the conversation is unread now. The next code is its own.
  emails.push({ number: '1700000000000000003', summary: 'Use 314159 to sign in.', at: world.clock + 8 * SECOND });
  arrived = 3;
  gmail();
  world.onTabOpened = (tab, url) => { read.add(BigInt(`0x${/[?&]message_id=([0-9a-f]+)/.exec(url)[1]}`).toString()); gmail(); };
  await world.look();
  await world.look();
  assert.deepEqual(world.posted.slice(2).flatMap((p) => p.messages.map((m) => m.text)), ['Your Contoso sign-in code\nUse 314159 to sign in.']);
  await until(() => world.tabs.length === 2 && !world.tabs[1].open, 'the second tab to be closed');
});

test('no conversation is opened without a code in it, for mail that was there before the watching, or for an older companion', async () => {
  // An email with numbers and no code: the companion finds nothing.
  const world = loadBackground({ tabs: true, mailboxes: { 0: feed('me@example.com', [], 1) } });
  await world.look();
  world.mailboxes[0] = feed('me@example.com', [codeMail(world, { subject: 'What we shipped in 2026', summary: 'A look back at the year.' })], 2);
  await world.look();
  assert.equal(world.posted.length, 1);
  assert.deepEqual(world.tabs, []);

  // A code that was already there when the watching began: its words are not even sent.
  const early = loadBackground({ tabs: true });
  early.mailboxes[0] = feed('me@example.com', [codeMail(early)]);
  await early.look();
  assert.deepEqual(early.posted, [{ messages: [], skipped: [{ from: 'GitHub', reason: 'early' }] }]);
  assert.deepEqual(early.tabs, []);
});

test('a tab that the user closes, or that Gmail never marks read, is let go', async () => {
  const world = loadBackground({ tabs: true, mailboxes: { 0: feed('me@example.com', [], 1) } });
  await world.look();
  world.mailboxes[0] = feed('me@example.com', [codeMail(world)], 2);
  world.onTabOpened = (tab) => { tab.open = false; };   // closed at once
  await world.look();
  assert.equal(world.tabs.length, 1);
  await new Promise((resolve) => setTimeout(resolve, 2300));   // the first check
  await world.settle();
  // The conversation is still unread. A look later does not open it again.
  await world.look();
  assert.equal(world.tabs.length, 1);
});

// --- Gmail's inbox page, kept open while a code is expected --------------------

/** A row of the inbox page, as the content script passes it on. Gmail builds an email's id from the time it arrived. */
const inboxRow = (at, text, from = 'noreply') => ({ id: ((BigInt(at) << 20n) + 7n).toString(16), from, text });
const CODE_ROW = 'Your Contoso sign-in code\nUse 577215 to sign in.';

/** The same email in Gmail's list of unread mail. */
const listedAs = (row, words) => entry({ from: row.from, ...words, number: BigInt(`0x${row.id}`).toString(), at: Number(BigInt(`0x${row.id}`) >> 20n) });

test('while a code is expected Gmail\'s inbox page is open in the background, and a code that shows up there is handed over once', async () => {
  const words = { from: 'noreply', subject: 'Your Contoso sign-in code', summary: 'Use 906173 to sign in.' };
  const world = loadBackground({ tabs: true, mailboxes: { 0: feed('me@example.com', [entry({ ...words, at: NOW - 9 * HOUR })], 3) } });
  const stop = await world.pageWaits();
  assert.equal(world.inboxTabs.length, 1);
  assert.equal(world.inboxTabs[0].url, 'https://mail.google.com/mail/u/0/#inbox');
  assert.equal(world.inboxTabs[0].active, false, 'the tab is not brought to the front');
  const tabId = world.inboxTabs[0].id;
  assert.deepEqual(await world.send({ type: 'mail-tab' }, { tabId }), { ok: true, watch: true });

  // A code arrives, behind this morning's unread one. The row has its own words.
  world.clock += 2 * SECOND;
  const row = inboxRow(world.clock - SECOND, CODE_ROW);
  const old = inboxRow(world.clock - 9 * MINUTE, 'Your Contoso sign-in code\nUse 141421 to sign in.');
  const plain = inboxRow(world.clock - SECOND, 'Lunch?\nShall we meet tomorrow');
  assert.deepEqual(await world.send({ type: 'mail-rows', rows: [row, old, plain, null, { id: 'x', text: 'code 111111' }] }, { tabId }), { ok: true });
  assert.deepEqual(world.posted, [{ messages: [{ from: 'noreply', text: CODE_ROW }], skipped: [] }], 'only the one that has just arrived');
  await world.send({ type: 'mail-rows', rows: [row] }, { tabId });
  assert.equal(world.posted.length, 1);
  await stop();

  // A little later Gmail's list has it as well, under the older words. It has been dealt with.
  world.mailboxes[0] = feed('me@example.com', [listedAs(row, words)], 3);
  await world.look();
  await world.look();
  assert.equal(world.posted.length, 1);
  assert.deepEqual(world.tabs, [], 'and no tab is opened to read it');

  // Not even after the browser restarted the background script.
  const again = loadBackground({ tabs: true, session: world.session, mailboxes: world.mailboxes });
  again.inboxTabs.push({ ...world.inboxTabs[0] });
  const stopAgain = await again.pageWaits();
  assert.equal(again.inboxTabs.length, 1, 'the tab that is open already is used');
  await again.send({ type: 'mail-rows', rows: [row] }, { tabId });
  assert.deepEqual(again.posted, []);
  await stopAgain();
});

test('only the inbox tab that the extension opened is listened to, and only while the switch is on', async () => {
  const world = loadBackground({ tabs: true, mailboxes: { 0: feed('me@example.com', [], 3) } });
  const stop = await world.pageWaits();
  const tabId = world.inboxTabs[0].id;
  const rows = [inboxRow(world.clock, CODE_ROW)];
  assert.deepEqual(await world.send({ type: 'mail-tab' }), { ok: true, watch: false }, 'the user\'s own Gmail tab, or any other page');
  assert.deepEqual(await world.send({ type: 'mail-rows', rows }), { ok: false });
  assert.deepEqual(await world.send({ type: 'mail-rows', rows }, { tabId, frameId: 3 }), { ok: false });
  await world.send({ type: 'mail-set', on: false }, { ownPage: true });
  assert.equal(world.inboxTabs[0].open, false, 'switched off: the tab is closed');
  assert.deepEqual(await world.send({ type: 'mail-rows', rows }, { tabId }), { ok: false });
  assert.deepEqual(world.posted, []);
  await stop();
});

test('the inbox page is closed once no page needs it, and one the user closed stays closed', async () => {
  const world = loadBackground({ tabs: true, mailboxes: { 0: feed('me@example.com', [], 3) } });
  await (await world.pageWaits())();
  assert.equal(world.inboxTabs.length, 1);
  world.clock += 31 * SECOND;
  await until(() => !world.inboxTabs[0].open, 'the inbox tab to be closed', 7000);

  // The next page that waits has it opened again.
  await (await world.pageWaits())();
  assert.equal(world.inboxTabs.length, 2);
  world.inboxTabs[1].open = false;   // by the user
  await world.look();
  await world.look();
  assert.equal(world.inboxTabs.length, 2);

  // One the user has gone to is theirs.
  world.clock += 40 * SECOND;
  await (await world.pageWaits())();
  assert.equal(world.inboxTabs.length, 3);
  world.inboxTabs[2].active = true;
  world.clock += 40 * SECOND;
  await until(() => !('inbox' in world.session), 'the tab to be let go', 7000);
  assert.equal(world.inboxTabs[2].open, true);
});

test('the inbox that is opened is the one of the account that codes come to, and none when signed out', async () => {
  const world = loadBackground({ tabs: true, mailboxes: { 0: feed('me@example.com', []), 1: feed('work@example.com', []) } });
  await world.look();
  assert.match(world.inboxTabs[0].url, /\/mail\/u\/0\/#inbox$/);
  world.mailboxes[1] = feed('work@example.com', [codeMail(world)]);
  world.onTabOpened = () => { world.mailboxes[1] = feed('work@example.com', []); };
  await world.look();
  assert.equal(world.posted.length, 1);
  world.inboxTabs[0].open = false;
  world.clock += 40 * SECOND;
  await (await world.pageWaits())();
  assert.match(world.inboxTabs[1].url, /\/mail\/u\/1\/#inbox$/);
  await until(() => !world.tabs[0].open, 'the tab to be closed');

  const signedOut = loadBackground({ tabs: true, mailboxes: { 0: 401 } });
  await signedOut.look();
  assert.deepEqual(signedOut.inboxTabs, []);
  const off = loadBackground({ tabs: true, mailOn: false });
  await (await off.pageWaits())();
  assert.deepEqual(off.inboxTabs, []);
});

test('no test leaves a page waiting', () => {
  assert.equal(waitingPages.size, 0, 'a test started a page waiting and did not answer it');
});
