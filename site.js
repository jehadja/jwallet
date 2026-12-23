"use strict";
const $ = selector => document.querySelector(selector);
const chapters = Array.from(document.querySelectorAll("article"));
const pages = Array.from(document.querySelectorAll("main > [id]"));
const link = (title, id) => {
    const a = document.createElement("a");
    a.href = "#" + id;
    a.textContent = title;
    return a;
};
const topics = $("#topics");
const groups = new Map();
const labels = new Map();
const aliases = {
    "default-wallet":"guide/single/deposit", "multiple-wallets":"guide/multi/new-wallet",
    purchases:"guide/purchases/payment", transfers:"guide/single/transfer",
    decimals:"guide/fractional/deposit", events:"guide/events/balance-updated-event",
    compatibility:"guide/introduction/upgrade", "guide/introduction/index":"guide",
};
for (const chapter of chapters) {
    chapter.tabIndex = -1;
    const name = chapter.dataset.group;
    if (!groups.has(name)) {
        const group = document.createElement("details");
        const summary = document.createElement("summary");
        summary.textContent = name;
        group.open = true;
        group.append(summary);
        groups.set(name, group);
        topics.append(group);
    }
    const a = link(chapter.querySelector("h2").textContent, chapter.id);
    groups.get(name).append(a);
    labels.set(chapter, a);
}
function showTopics(open) {
    topics.classList.toggle("open", open);
    $("#contents").setAttribute("aria-expanded", String(open));
}
$("#contents").onclick = () => showTopics(!topics.classList.contains("open"));
topics.onclick = event => { if (event.target.closest("a")) showTopics(false); };

function setMenu(open) {
    $("#nav").classList.toggle("open", open);
    $("#toggle").setAttribute("aria-expanded", String(open));
}
$("#toggle").onclick = () => setMenu(!$("#nav").classList.contains("open"));
$("#nav").onclick = () => setMenu(false);

function setTheme(dark) {
    document.documentElement.classList.toggle("dark", dark);
    $("#theme use").setAttribute("href", dark ? "#sun" : "#moon");
    $("#theme").setAttribute("aria-label", dark ? "Use light theme" : "Use dark theme");
}
setTheme(localStorage.getItem("theme") === "dark");
$("#theme").onclick = () => {
    const dark = !document.documentElement.classList.contains("dark");
    setTheme(dark);
    localStorage.setItem("theme", dark ? "dark" : "light");
};

function navigate() {
    const hash = location.hash.slice(1);
    const id = Object.hasOwn(aliases, hash) ? aliases[hash] : hash;
    const chapter = chapters.find(el => el.id === id);
    const page = chapter ? $("#documentation") : pages.find(el => el.id === id && el !== $("#documentation")) || $("#home");
    for (const el of pages) el.hidden = el !== page;
    for (const el of chapters) el.hidden = el !== chapter;
    document.body.classList.toggle("reading", Boolean(chapter));
    showTopics(false);
    if (chapter) {
        const i = chapters.indexOf(chapter);
        groups.get(chapter.dataset.group).open = true;
        $("#group").textContent = chapter.dataset.group;
        $("#source").href = "https://github.com/jehadja/jwallet/blob/main/" + chapter.dataset.source;
        $("#source").textContent = chapter.dataset.source.endsWith(".rs") ? "Rust source ↗" : "Project files ↗";
        $("#original").href = "https://github.com/bavix/laravel-wallet/blob/8d1b74ba3d24e98821fe4391633b7d910a91159a/docs/guide/" + chapter.dataset.topic + ".md";
        for (const [button, dest] of [[$("#previous"), chapters[i-1]], [$("#next"), chapters[i+1] || $("#playground")]]) {
            button.hidden = !dest;
            if (!dest) continue;
            button.href = "#" + dest.id;
            button.querySelector("span").textContent = dest.querySelector("h2").textContent;
        }
    }
    const selected = chapter ? "#guide" : "#" + page.id;
    for (const anchor of document.querySelectorAll("nav a, aside a")) {
        const current = anchor.closest("aside") ? anchor === labels.get(chapter) : anchor.hash === selected && anchor.hash !== "";
        if (current) anchor.setAttribute("aria-current", "page");
        else anchor.removeAttribute("aria-current");
    }
    const title = (chapter || page).querySelector("h2").textContent;
    document.title = page.id === "home" ? "Jwallet · Virtual wallets for Laravel Rust" : title + " · Jwallet";
    setMenu(false);
    window.scrollTo(0, 0);
    if (chapter) {
        const a = labels.get(chapter);
        if (a.offsetTop < topics.scrollTop || a.offsetTop + a.offsetHeight > topics.scrollTop + topics.clientHeight) {
            topics.scrollTop = a.offsetTop - topics.clientHeight / 3;
        }
        chapter.focus({preventScroll:true});
    }
}
window.addEventListener("hashchange", navigate);
navigate();

const search = $("#searchDialog");
function find() {
    const matches = $("#matches");
    matches.replaceChildren();
    const term = $("#query").value.trim().toLowerCase();
    for (const el of [...chapters, $("#playground"), $("#benchmarks")]) {
        const heading = el.querySelector("h2").textContent;
        const label = el.dataset.group ? el.dataset.group + " › " + heading : heading;
        const text = (label + " " + el.textContent).toLowerCase();
        if (!term.split(/\s+/).every(word => text.includes(word))) continue;
        const a = link(label, el.id);
        a.onclick = () => search.close();
        matches.append(a);
    }
    if (!matches.childElementCount) matches.textContent = "No matching pages. Try “deposit” or “transfer”.";
}
$("#find").onclick = () => {
    $("#query").value = "";
    find();
    search.showModal();
};
$("#query").oninput = find;
$("#query").onkeydown = event => {
    if (event.key === "Enter") {
        event.preventDefault();
        $("#matches a")?.click();
    }
};
window.addEventListener("keydown", event => {
    if (event.key === "Escape") {setMenu(false); showTopics(false);}
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        $("#find").click();
    }
});
for (const pre of document.querySelectorAll("pre")) {
    const button = document.createElement("button");
    button.textContent = "Copy";
    button.onclick = async () => {
        try {
            await navigator.clipboard.writeText(pre.querySelector("code").textContent);
            button.textContent = "Copied";
        } catch {
            const range = document.createRange();
            range.selectNodeContents(pre.querySelector("code"));
            window.getSelection().removeAllRanges();
            window.getSelection().addRange(range);
            button.textContent = "Selected";
        }
        setTimeout(() => { button.textContent = "Copy"; }, 1600);
    };
    pre.append(button);
}

const preview = document.documentElement.hasAttribute("data-preview");
if (preview) {
    $("#runtime").textContent = "Browser preview · These examples use JavaScript integer arithmetic with test values. Run the local Laravel Rust app to verify the ledger in SQLite.";
    $("#runner button").lastChild.textContent = "Preview example";
}

// These five fixed scenarios illustrate the local HTTP examples without storing funds.
function previewExample(name, value) {
    const amount = BigInt(value);
    if ((name === "transfer" && amount < 40n) || (name === "purchase" && amount < 100n)
        || (name === "decline" && amount > 100n)) {
        return {error: "Check the deposit amount for this example."};
    }
    const steps = [];
    let stored = 0n, entries = 0, recipient = null;
    function add(action, delta, count) {
        stored += delta;
        steps.push({action, balance: String(stored)});
        entries += count;
    }
    add("Opening balance", 0n, 0);
    add("Deposit", amount, 1);
    switch (name) {
    case "wallet":
        add("Withdraw 1", -1n, 1);
        add("Force withdraw 200", -200n, 1);
        break;
    case "decimal":
        add("Deposit 1.37", 137n, 1);
        break;
    case "transfer":
        add("Transfer 40", -40n, 2);
        recipient = "40";
        break;
    case "purchase":
        add("Purchase for 100", -100n, 2);
        add("Refund 100", 100n, 2);
        recipient = "0";
        break;
    case "decline":
        add("Insufficient funds", 0n, 0);
        break;
    }
    const formatted = String(stored / 100n) + "." + String(stored % 100n).padStart(2, "0");
    return {steps, stored: String(stored), entries, recipient, formatted};
}

const recipes = {
    wallet: ["10", "Withdraw 1, then force a withdrawal of 200. This can make the balance negative.",
        'wallet.withdraw(&user, "1", None, true).await?;\nwallet.force_withdraw(&user, "200", None, true).await?;'],
    decimal: ["100", "Add 1.37 major units to a wallet with two decimal places.",
        'wallet.deposit_float(&user, "1.37", None, true).await?;'],
    transfer: ["100", "Transfer 40 to another user. Start with at least 40.",
        'wallet.transfer(WalletTarget::Holder(&user), WalletTarget::Holder(&recipient), "40", None).await?;'],
    purchase: ["100", "Buy an item for 100 and refund it. Start with at least 100.",
        'payments.pay(&user, &item, false).await?;\npayments.refund(&user, &item, false, false).await?;'],
    decline: ["100", "Deposit 1 to 100 and try to withdraw 101. Check that only the deposit was recorded.",
        'let result = wallet.withdraw(&user, "101", None, true).await;']
};
const output = $("#output"), example = $("#example"), amount = $("#amount");
function update() {
    output.textContent = preview ? "Preview the example to see each balance in minor units." : "Run the example to see each balance and the final SQLite record.";
    $("#sample").textContent = 'wallet.deposit(&user, "' + (amount.validity.valid ? amount.value : recipes[example.value][0]) +
        '", None, true).await?;\n' + recipes[example.value][2] + '\nlet balance = wallet.balance(&user).await?;';
}
function choose() {
    const [value, hint] = recipes[example.value];
    amount.value = value;
    $("#hint").textContent = hint;
    update();
}
example.onchange = choose;
amount.oninput = update;
for (const a of document.querySelectorAll("[data-example]")) {
    a.onclick = () => {example.value = a.dataset.example; choose();};
}
choose();

function print(tag, text) {
    const item = document.createElement(tag);
    item.textContent = text;
    output.append(item);
    return item;
}
$("#runner").onsubmit = async event => {
    event.preventDefault();
    const selected = example.value, deposit = amount.value;
    const submit = $("#runner button");
    submit.disabled = true;
    output.textContent = preview ? "Calculating…" : "Running on Laravel Rust…";
    try {
        const response = preview ? null : await fetch("/api/examples/" + selected + "/" + deposit, {
            method: "POST", headers: {Accept:"application/json"}
        });
        const data = preview ? previewExample(selected, deposit) : await response.json();
        if (selected !== example.value || deposit !== amount.value) return;
        if (data.error || (response && !response.ok)) {
            output.textContent = data.error || "The example failed.";
            return;
        }
        output.replaceChildren();
        for (const step of data.steps) {
            const row = print("div", step.action);
            const value = document.createElement("b");
            value.textContent = step.balance;
            row.append(value);
        }
        if (data.recipient !== null) print("p", (selected === "purchase" ? "Item" : "Recipient") + " balance · " + data.recipient);
        print("p", data.entries + (data.entries === 1 ? " confirmed entry" : " confirmed entries"));
        print("strong", (preview ? "Preview balance · " : "SQLite balance · ") + data.stored);
        if (selected === "decimal") print("p", "Major units · " + data.formatted);
    } catch {
        output.textContent = preview ? "Preview failed. Check your input." : "Could not reach the local Laravel Rust app. Check the server and try again.";
    } finally {
        submit.disabled = false;
    }
};
