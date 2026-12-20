
const assert = require("node:assert/strict");
const { spawn } = require("node:child_process");
const path = require("node:path");

const helper = process.argv[2];
if (!helper) throw new Error("Pass the official nightly yapfast-plugins.exe path");
const child = spawn(helper, ["run"], { windowsHide: true });
const plugin = "io.github.dmor-me.favorite-gif-folders";
const wasm = path.resolve(__dirname, "../plugin.wasm");
const storage = new Map();
const folder = { id: "cats", name: "Cats", urls: ["https://media.tenor.com/cat.gif"] };
const sample = Buffer.from(JSON.stringify({
    format: "FavoriteGifFolders", version: 3, name: "Imported cats",
    library: { version: 3, folders: [folder], saved: [
        { url: folder.urls[0], src: folder.urls[0], name: "Cat" },
        { url: "https://media.tenor.com/other.gif", src: "https://media.tenor.com/other.gif", name: "Other" },
    ] },
}));
let seq = 0;
let buffer = Buffer.alloc(0);
let account = "account-a";
let dialog, composer, inserted, exported;
let holdAccount = false;
let heldReply;
let released = false;
let failure;
const reports = [];

function send(payload, kind = 2) {
    const body = Buffer.from(JSON.stringify(payload));
    const header = Buffer.alloc(13);
    header.writeUInt32LE(body.length);
    header[4] = kind;
    header.writeBigUInt64LE(BigInt(++seq), 5);
    child.stdin.write(Buffer.concat([header, body]));
}

function handle(message) {
    if (message.t === "fault") throw new Error(JSON.stringify(message));
    if (message.t !== "call") {
        reports.push(message);
        return;
    }
    const { method, payload } = message.request;
    const reply = value => send({ t: "return", plugin, call: message.call, answer: { ok: value } }, 3);
    switch (method) {
        case "account.me":
            if (holdAccount) { heldReply = reply; return; }
            return reply({ id: account });
        case "storage.get": return reply(storage.get(payload.key) ?? null);
        case "storage.set": storage.set(payload.key, payload.value); return reply(true);
        case "storage.delete": storage.delete(payload.key); return reply(true);
        case "ui.set_slot": composer = payload.tree; return reply(true);
        case "ui.open_dialog": dialog = payload.tree; return reply(true);
        case "ui.clear_slot": dialog = undefined; return reply(true);
        case "ui.notice": return reply(true);
        case "files.open": return reply({ opened: true, body: 1, bytes: sample.length });
        case "http.read": {
            assert.equal(payload.body, 1);
            // Force multiple reads even for the short test collection.
            const end = Math.min(payload.offset + 71, sample.length);
            return reply({ data_base64: sample.subarray(payload.offset, end).toString("base64"),
                offset: payload.offset, bytes: sample.length, eof: end === sample.length });
        }
        case "http.release": released = true; return reply(true);
        case "files.save": exported = JSON.parse(payload.text); return reply({ saved: true });
        case "composer.insert": inserted = payload; return reply(true);
        default: throw new Error("Unexpected host call " + method);
    }
}

child.on("error", error => { failure = error; });
child.stderr.on("data", bytes => process.stderr.write(bytes));
child.stdout.on("data", bytes => {
    try {
        buffer = Buffer.concat([buffer, bytes]);
        while (buffer.length >= 13 && buffer.length >= 13 + buffer.readUInt32LE()) {
            const end = 13 + buffer.readUInt32LE();
            const message = JSON.parse(buffer.subarray(13, end));
            buffer = buffer.subarray(end);
            handle(message);
        }
    } catch (error) { failure = error; }
});

function click(id, value = "", slot = "dialog") {
    send({ t: "input", plugin, input: { kind: "widget", id, value, slot, subject: "discord:123" } });
}

function cells() { return dialog?.rows.flatMap(row => row.cells) ?? []; }
function tile() { return cells().find(cell => cell.kind === "tile" && cell.text === "Cat"); }
async function until(check, name) {
    const deadline = Date.now() + 15_000;
    while (!check()) {
        if (failure) throw failure;
        if (Date.now() > deadline) throw new Error("Timed out: " + name);
        await new Promise(resolve => setTimeout(resolve, 10));
    }
}

async function activate() {
    composer = undefined;
    send({ t: "activate", plugin, load: { wasm, memory_pages: 1024, wasi: false } });
    await until(() => composer, "composer control");
}

(async () => {
    send({ t: "hello", api: 1 }, 1);
    await until(() => reports.some(report => report.t === "ready"), "helper handshake");
    holdAccount = true;
    await activate();
    await until(() => heldReply, "startup account reply");
    click("open", "", "composer");
    holdAccount = false;
    heldReply({ id: account });
    await until(() => dialog, "gallery opens from one click");
    click("import");
    await until(tile, "imported GIF visible");
    assert(released);
    click("folder-label:0", "Cats");
    await until(() => cells().filter(cell => cell.kind === "tile").length === 1, "folder filter");
    click("export");
    await until(() => exported, "export file");
    assert.equal(exported.format, "FavoriteGifFolders");
    assert.equal(exported.library.folders[0].name, "Cats");
    click(tile().id);
    await until(() => inserted && !dialog, "draft inserted");
    assert.deepEqual(inserted, { room: "discord:123", text: folder.urls[0] });
    account = "account-b";
    click("open", "", "composer");
    await until(() => cells().some(cell => cell.kind === "empty"), "second account empty");
    account = "account-a";
    click("open", "", "composer");
    await until(tile, "first account restored");
    console.log("PASS: stock nightly helper, startup click, chunked JSON import/export, folder filter, draft insertion, account isolation.");
})().catch(error => {
    console.error(error);
    process.exitCode = 1;
}).finally(() => child.kill());

