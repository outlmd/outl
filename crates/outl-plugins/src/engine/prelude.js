globalThis.__OUTL = { def: null, commands: {}, opHooks: [], transformers: {}, sync: null, pageViews: {}, readLater: [], rlErr: null };

// definePlugin (from @outl/plugin-sdk) calls this in the bundle.
globalThis.__outl_register = (def) => { globalThis.__OUTL.def = def; };

globalThis.console = {
    log:   (...a) => __outl_log(a.map(String).join(' ')),
    warn:  (...a) => __outl_log(a.map(String).join(' ')),
    error: (...a) => __outl_log(a.map(String).join(' ')),
    info:  (...a) => __outl_log(a.map(String).join(' ')),
};

function __outl_ctx() {
    const O = globalThis.__OUTL;
    const read = (q) => JSON.parse(__outl_read(JSON.stringify(q)));
    O.today = () => read({ kind: 'today' });
    return {
        ops: { onOp: (cb) => { O.opHooks.push(cb); } },
        commands: { register: (id, h) => { O.commands[id] = h; } },
        content: { register: (lang, fn) => { O.transformers[lang] = fn; } },
        sync: { register: (transport) => { O.sync = transport; } },
        blocks: {
            query: (f) => read({ kind: 'blocks', filter: f || {} }),
            get: (id) => read({ kind: 'block', id }),
            edit: (id, text) => __outl_emit(JSON.stringify({ op: 'edit-text', node: id, text })),
            create: (parent, text) => __outl_emit(JSON.stringify({ op: 'create-under', parent, text })),
            createAfter: (after, text) => __outl_emit(JSON.stringify({ op: 'create-after', after, text })),
            move: (id, target) => __outl_emit(JSON.stringify({ op: 'move', node: id, target })),
            toggleTodo: (id) => __outl_emit(JSON.stringify({ op: 'toggle-todo', node: id })),
            delete: (id) => __outl_emit(JSON.stringify({ op: 'delete', node: id })),
            appendTree: (parent, tree) => __outl_emit(JSON.stringify({ op: 'append-tree', target: { toParent: parent }, tree })),
            setProp: (id, key, value) => __outl_emit(JSON.stringify({ op: 'set-prop', target: { block: id }, key: String(key), value: value == null ? null : String(value) })),
        },
        page: {
            list: () => read({ kind: 'pages' }),
            create: (slug) => __outl_emit(JSON.stringify({ op: 'ensure-page', slug })),
            appendTree: (slug, tree) => __outl_emit(JSON.stringify({ op: 'append-tree', target: { toPage: slug }, tree })),
            setProp: (slug, key, value) => __outl_emit(JSON.stringify({ op: 'set-prop', target: { page: slug }, key: String(key), value: value == null ? null : String(value) })),
            open: () => { throw new Error('ctx.page.open is not available yet in this outl version (roadmap)'); },
            today: () => O.today(),
        },
        views: { register: (pageType, fn) => { O.pageViews[String(pageType).toLowerCase()] = fn; } },
        capture: { onReadLater: (cb) => { O.readLater.push(cb); } },
        template: {
            list: () => read({ kind: 'templates' }),
            instantiate: (name, targetBlock) => __outl_emit(JSON.stringify({ op: 'instantiate-template', name, under: targetBlock })),
        },
        // API 1.2: which writes the host did not land. `tag` stamps the writes
        // that follow in this turn, `rejected` lists what earlier runs lost,
        // `ack` forgets what the plugin has handled.
        writes: {
            tag: (label) => __outl_writes_tag(JSON.stringify(label == null ? null : String(label))),
            // The host hands the list over on the first call of a turn and
            // `undefined` after that; it is parsed once per distinct list. A
            // copy of the array, so one call cannot reorder what the next returns.
            rejected: () => {
                const raw = __outl_writes_rejected();
                if (raw !== undefined && raw !== O.rejectedRaw) { O.rejectedRaw = raw; O.rejectedVal = JSON.parse(raw); }
                return O.rejectedVal.slice();
            },
            // Only a number is a sequence number; text and arrays are ignored.
            ack: (upToSeq) => __outl_writes_ack(typeof upToSeq === 'number' ? String(upToSeq) : 'not a number'),
        },
        config: { get: () => JSON.parse(__outl_config()) },
        log: { info: (m) => __outl_log(String(m)), warn: (m) => __outl_log(String(m)), error: (m) => __outl_log(String(m)) },
        ui: {
            notify: (m) => __outl_notify(String(m)),
            render: (html) => __outl_render(String(html)),
        },
        // Declared in the SDK + manifest permissions, not yet wired in the
        // engine. Stubbed to fail loudly (clear message > `undefined is not a
        // function`) so authors know it's roadmap, not a typo.
        storage: {
            get: (key) => JSON.parse(__outl_storage_get(String(key))),
            set: (key, value) => __outl_storage_set(String(key), JSON.stringify(value === undefined ? null : value)),
            delete: (key) => __outl_storage_delete(String(key)),
        },
        // Read-only from the plugin's side: the value lives in the OS keychain,
        // set out-of-band by the user (`outl plugin secret set` / a client's
        // plugin settings). Returns null when unset. Gated by `secrets`.
        secrets: {
            get: (key) => JSON.parse(__outl_secret_get(String(key))),
        },
        // Read-later articles stored by the host. Gated by `read-page`; throws
        // on a path that is not `assets/<64 hex>.md`, null when not here yet.
        assets: { readText: (p) => JSON.parse(__outl_asset_read(String(p))) },
        net: {
            // Blocking under the hood (on the plugin's own thread). The native
            // returns { ok, status, body } (or { ok:false, error }); we wrap it
            // in a FetchResponse with text()/json() so the SDK shape holds.
            // Host must be covered by an approved network:<domain> permission.
            fetch: (url, opts) => {
                const raw = JSON.parse(__outl_fetch(String(url), JSON.stringify(opts || {})));
                return {
                    ok: !!raw.ok,
                    status: raw.status || 0,
                    headers: raw.headers || {},
                    error: raw.error,
                    text: () => raw.body || '',
                    json: () => JSON.parse(raw.body || 'null'),
                };
            },
        },
    };
}

globalThis.__outl_activate = () => {
    const O = globalThis.__OUTL;
    if (O.def && typeof O.def.activate === 'function') {
        O.def.activate(__outl_ctx());
    }
};

globalThis.__outl_dispatchCommand = (id, args) => {
    const h = globalThis.__OUTL.commands[id];
    if (h) { h(args); }
};

// Returns the page view's descriptor ({ kind, ... }) as JSON, or null when the
// plugin registered no view for the page type or the view declined.
globalThis.__outl_dispatchPageView = (pageType, page) => {
    const fn = globalThis.__OUTL.pageViews[String(pageType).toLowerCase()];
    if (!fn) { return null; }
    const r = fn(page);
    return r == null ? null : JSON.stringify(r);
};

// Deliver one read-later capture to every registered hook. A throw (or a
// rejected promise from an async hook) is recorded so the host can fall back
// to the plain journal line instead of losing the capture.
globalThis.__outl_dispatchReadLater = (ev) => {
    const O = globalThis.__OUTL;
    O.rlErr = null;
    for (const cb of O.readLater) {
        const r = cb(ev);
        if (r && typeof r.then === 'function') {
            r.then(undefined, (e) => { O.rlErr = String(e); });
        }
    }
};
globalThis.__outl_hasReadLater = () => globalThis.__OUTL.readLater.length > 0;

globalThis.__outl_dispatchOp = (op) => {
    for (const cb of globalThis.__OUTL.opHooks) { cb(op); }
};

// Returns the transformer's descriptor object ({ kind, content }) or null.
// The host stringifies/None-checks the return value (not the buffer).
globalThis.__outl_dispatchTransform = (lang, input) => {
    const fn = globalThis.__OUTL.transformers[lang];
    if (!fn) { return null; }
    try {
        const r = fn(input);
        return r == null ? null : JSON.stringify(r);
    } catch (e) {
        return null;
    }
};

// Sync transport: hand the plugin local ops to ship; ask it for remote ops.
// `push`/`pull` are the methods on the object passed to ctx.sync.register.
globalThis.__outl_syncPush = (opsJsonl) => {
    const s = globalThis.__OUTL.sync;
    if (s && typeof s.push === 'function') { try { s.push(opsJsonl); } catch (e) {} }
};
globalThis.__outl_syncPull = () => {
    const s = globalThis.__OUTL.sync;
    if (!s || typeof s.pull !== 'function') { return null; }
    try {
        const r = s.pull();
        return r == null ? null : String(r);
    } catch (e) {
        return null;
    }
};
