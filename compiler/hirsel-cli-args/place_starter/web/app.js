import {connect, ok, returned} from './session.js';

const byId = id => document.getElementById(id);
const status = byId('status');
const rows = byId('notes');
const availability = byId('notes-status');
const login = byId('login');
const workspace = byId('workspace');
const edit = byId('edit');
const save = edit.querySelector('button');
let active;
let saving = false;

const DEV_TOKEN_KEY = 'hirsel:dev-token';
const isLoopbackDev = location.protocol === 'http:' && (
  location.hostname === '127.0.0.1' || location.hostname === 'localhost' || location.hostname === '[::1]'
);

function readSavedDevToken() {
  if (!isLoopbackDev) return null;
  try {
    return globalThis.sessionStorage?.getItem(DEV_TOKEN_KEY) ?? null;
  } catch {
    return null;
  }
}

function writeSavedDevToken(token) {
  if (!isLoopbackDev) return;
  try {
    if (token) globalThis.sessionStorage?.setItem(DEV_TOKEN_KEY, token);
    else globalThis.sessionStorage?.removeItem(DEV_TOKEN_KEY);
  } catch {}
}

const signInAgain = {
  BindingRevoked: 'Access was revoked. Sign in again.',
  Unbound: 'The credential no longer grants access. Sign in again.',
  ConnectDenied: 'The Place refused the connection. Sign in again.',
  Behind: 'The Place could not resume this session. Sign in again.',
  BookmarkReset: 'The Place reset this session. Sign in again.',
  Fenced: 'This session ended. Sign in again.',
  Closed: 'The connection closed. Sign in again.',
  StorageUnavailable: 'Session storage is unavailable. Sign in again.',
  SubjectTooLong: 'The Place refused the credential subject. Sign in again.',
  Incompatible: 'The Place changed. Reload the page to sign in again.',
};

function updateSave() {
  save.disabled = saving || active?.state !== 'Ready';
}

function renderNotes(sub) {
  const notes = sub.rows('notes');
  if (notes.tag !== 'Ready') {
    rows.replaceChildren();
    availability.textContent = notes.tag === 'Pending'
      ? 'Waiting for notes from the Place.'
      : 'Notes unavailable. The subscription ended.';
    return;
  }
  availability.textContent = '';
  rows.replaceChildren(...notes.value.flatMap(row => {
    if (row.value.tag !== 'Some') return [];
    const item = document.createElement('li');
    item.textContent = `${row.key}. ${row.value.value.text} (${row.value.value.owner})`;
    return [item];
  }));
}

async function signIn(token) {
  const place = await connect(location.origin, token);
  active = place;
  byId('token').value = '';
  login.hidden = true;
  workspace.hidden = false;
  status.textContent = 'Signed in.';

  const notes = place.subscribeDecoded.modules.main.entries.notes(undefined, () => {
    if (active === place && place.state === 'Ready') renderNotes(notes);
  });
  const connectionChanged = state => {
    if (state === 'Ready') {
      renderNotes(notes);
    } else {
      rows.replaceChildren();
      availability.textContent = state === 'CredentialNeeded'
        ? 'Notes unavailable. Checking your sign-in.'
        : 'Notes unavailable. Reconnecting to the Place.';
    }
    const reason = signInAgain[state];
    if (reason) {
      if (state === 'BindingRevoked' || state === 'Unbound' || state === 'ConnectDenied') {
        writeSavedDevToken(null);
      }
      active = undefined;
      saving = false;
      stop();
      notes.unsubscribe();
      void place.close().catch(console.error);
      byId('note').value = '';
      workspace.hidden = true;
      login.hidden = false;
      status.textContent = reason;
    }
    updateSave();
  };
  const stop = place.observeState(connectionChanged);
  connectionChanged(place.state);
}

const loginButton = login.querySelector('button');
async function submitToken(token) {
  if (loginButton.disabled) return;
  loginButton.disabled = true;
  try {
    await signIn(token);
    writeSavedDevToken(token);
  } catch (error) {
    status.textContent = `Sign-in unavailable. ${error.message}`;
  } finally {
    loginButton.disabled = false;
  }
}

login.addEventListener('submit', event => {
  event.preventDefault();
  return submitToken(byId('token').value.trim());
});
if (isLoopbackDev) {
  const hashToken = new URLSearchParams(location.hash.slice(1)).get('dev-token');
  if (hashToken) {
    writeSavedDevToken(hashToken);
    history.replaceState(null, '', location.pathname + location.search);
    void submitToken(hashToken);
  } else {
    const saved = readSavedDevToken();
    if (saved) void submitToken(saved);
  }
}

edit.addEventListener('submit', async event => {
  event.preventDefault();
  if (save.disabled || active?.state !== 'Ready') return;
  const place = active;
  const id = byId('number').valueAsNumber;
  saving = true;
  updateSave();
  status.textContent = `Saving note ${id}...`;
  try {
    ok(returned(await place.call.modules.main.entries.write_note({id, text: byId('note').value})));
    if (active === place) status.textContent = `Saved note ${id}.`;
  } catch (error) {
    if (active === place) status.textContent = error.message;
  } finally {
    if (active === place) {
      saving = false;
      updateSave();
    }
  }
});
