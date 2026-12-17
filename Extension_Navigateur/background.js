// Search - extension : ON/OFF par clic sur l'icône, envoi des annonces au logiciel Search (lancé sur ce PC).
const PORTS = Array.from({ length: 13 }, (_, i) => 8777 + i);
let portCache = null;
let derniereErreur = "";

// fetch avec délai maximum : évite qu'une requête reste bloquée et fige le scan
function ft(url, opts) {
  const c = new AbortController();
  const t = setTimeout(() => c.abort(), 2500);
  return fetch(url, { ...opts, signal: c.signal }).finally(() => clearTimeout(t));
}

async function trouverServeur() {
  for (const p of portCache ? [portCache, ...PORTS] : PORTS) {
    try {
      const r = await ft(`http://127.0.0.1:${p}/api/version`);
      if (r.ok) { portCache = p; return p; }
    } catch (e) { derniereErreur = String((e && e.message) || e); }
  }
  portCache = null;
  return null;
}

// ---------- ON / OFF
async function estActif() {
  const d = await chrome.storage.local.get("actif");
  return d.actif === true;
}

async function majIcone() {
  const a = await estActif();
  const e = a ? "on" : "off";
  chrome.action.setIcon({ path: { 16: e + "16.png", 48: e + "48.png", 128: e + "128.png" } });
  chrome.action.setTitle({ title: a ? "Search ACTIF : scan en cours (clic pour désactiver)" : "Search DÉSACTIVÉ (clic pour activer)" });
  if (!a) chrome.action.setBadgeText({ text: "" });
}

async function tester() {            // à l'activation : vérifie que Search est joignable et le dit
  const port = await trouverServeur();
  chrome.notifications.create("search-test", {
    type: "basic", iconUrl: "on128.png", title: "Search", silent: true,
    message: port ? "Connecté à Search (port " + port + "). Tu peux défiler."
                  : "Impossible de joindre Search (" + (derniereErreur || "pas de réponse") + "). Lance Lancer_Search.bat.",
  });
}

chrome.action.onClicked.addListener(async () => {
  const nouveau = !(await estActif());
  chrome.storage.local.set({ actif: nouveau });
  if (nouveau) tester();
});
chrome.storage.onChanged.addListener((c, zone) => { if (zone === "local" && c.actif) majIcone(); });
chrome.runtime.onStartup.addListener(majIcone);
majIcone();

// ---------- envoi manuel (clic droit / Alt+Shift+S)
function badge(tab, texte, couleur, titre) {
  if (!tab || tab.id === undefined) return;
  chrome.action.setBadgeText({ text: texte, tabId: tab.id });
  chrome.action.setBadgeBackgroundColor({ color: couleur, tabId: tab.id });
  chrome.action.setTitle({ title: titre, tabId: tab.id });
  setTimeout(() => chrome.action.setBadgeText({ text: "", tabId: tab.id }), 2500);
}

function alerte(message) {
  chrome.notifications.create({ type: "basic", iconUrl: "on128.png", title: "Search", message });
}

async function lirePage(tabId) {
  const vide = { texte: "", lien: "", article: "", href: "" };
  try {
    const [res] = await chrome.scripting.executeScript({
      target: { tabId },
      func: () => {
        const sel = window.getSelection();
        const out = { texte: String(sel), lien: "", article: "", href: location.href };
        try {
          let n = sel.anchorNode;
          n = n && (n.nodeType === 1 ? n : n.parentElement);
          const art = n && n.closest('[role="article"], article');
          if (art) {
            out.article = art.innerText || "";
            const motif = /\/(posts|permalink|videos?|reels?|p|status)\/|story_fbid|feed\/update/;
            const a = [...art.querySelectorAll("a[href]")].find((x) => motif.test(x.href));
            if (a) out.lien = a.href;
          }
        } catch (e) { /* ignoré */ }
        return out;
      },
    });
    return res.result || vide;
  } catch (e) {
    return vide;
  }
}

async function envoyer(tab, url, selection, article) {
  url = url || (tab && tab.url) || "";
  if (!url) {
    badge(tab, "X", "#e0566b", "Page illisible");
    return alerte("Impossible de lire l'adresse de cette page. Recharge la page (F5) puis recommence.");
  }
  const port = await trouverServeur();
  if (!port) {
    badge(tab, "X", "#e0566b", "Search n'est pas lancé");
    return alerte("Search n'est pas lancé. Ouvre Lancer_Search.bat puis recommence.");
  }
  const sel = (selection || "").trim();
  const contexte = (article || sel).trim();
  const titre = String(sel || contexte.slice(0, 120) || (tab && tab.title) || url).slice(0, 140);
  try {
    const r = await ft(`http://127.0.0.1:${port}/api/ajouter`, {
      method: "POST",
      body: JSON.stringify({ url, titre, texte: contexte.slice(0, 4000) }),
    });
    const d = await r.json();
    if (!d.ok) return badge(tab, "X", "#e0566b", "Lien refusé");
    if (d.exclu) return badge(tab, "EXC", "#e0566b", "Exclu : " + d.exclu);
    badge(tab, d.nouveau ? "OK" : "=", "#2ecc8f", d.nouveau ? "Ajouté à Search" : "Déjà dans Search");
  } catch (e) {
    badge(tab, "X", "#e0566b", "Erreur d'envoi");
    alerte("Erreur d'envoi vers Search : " + e);
  }
}

chrome.runtime.onInstalled.addListener((details) => {
  chrome.contextMenus.create({ id: "search-envoyer", title: "Envoyer vers Search", contexts: ["page", "link", "selection"] });
  majIcone();
  if (details.reason === "install" || details.reason === "update") injecterDansOnglets();
});

// Après installation ou rechargement de l'extension, les onglets déjà ouverts gardent l'ancien
// script jusqu'à F5 : on y lance la nouvelle version (elle remplace l'ancienne, voir content.js).
async function injecterDansOnglets() {
  const motifs = chrome.runtime.getManifest().content_scripts[0].matches;
  let onglets = [];
  try { onglets = await chrome.tabs.query({ url: motifs }); } catch (e) { return; }
  for (const t of onglets) {
    if (t.id === undefined || t.discarded) continue;
    chrome.scripting.executeScript({ target: { tabId: t.id }, files: ["content.js"] }).catch(() => {});
  }
}

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  const r = await lirePage(tab.id);
  envoyer(tab, info.linkUrl || r.lien || info.pageUrl || r.href, info.selectionText || r.texte, r.article);
});

chrome.commands.onCommand.addListener(async (cmd) => {
  if (cmd !== "envoyer") return;
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (!tab) return;
  const r = await lirePage(tab.id);
  envoyer(tab, r.lien || r.href || tab.url, r.texte, r.article);
});

// ---------- messages du script de page (scan en temps réel)
let derniereNotif = 0;
function notifier(msg) {            // une petite notification (max 1 / 15 s) pour voir que ça arrive dans Search
  if (Date.now() - derniereNotif < 15000) return;
  derniereNotif = Date.now();
  chrome.notifications.create("search-scan", {
    type: "basic", iconUrl: "on128.png", title: "Search : nouvelle annonce" + (msg.info ? " · " + msg.info : ""),
    message: String(msg.titre || "").slice(0, 110), silent: true,
  });
}
chrome.runtime.onMessage.addListener((msg, sender, rep) => {
  if (msg.type === "stats") {
    const t = sender.tab && sender.tab.id;
    if (t !== undefined) {
      chrome.action.setBadgeBackgroundColor({ color: "#2ecc8f", tabId: t });
      chrome.action.setBadgeText({ tabId: t, text: msg.envoyees ? String(msg.envoyees) : "" });
    }
    return false;
  }
  (async () => {
    const port = await trouverServeur();
    if (!port) return rep(null);
    try {
      const analyser = msg.type === "analyser";
      const chemin = analyser ? "analyser" : msg.type === "ping" ? "extping" : "ajouter";
      const corps = analyser ? { texte: msg.texte, publie: msg.publie, url: msg.url }
        : msg.type === "ping" ? { actif: msg.actif, vus: msg.vus, page: msg.page, v: chrome.runtime.getManifest().version }
        : { url: msg.url, titre: msg.titre, texte: msg.texte, mode: msg.mode, score: msg.score, reponses: msg.reponses, auteur: msg.auteur, profil: msg.profil, publie: msg.publie };
      const r = await ft(`http://127.0.0.1:${port}/api/${chemin}`,
                            { method: "POST", body: JSON.stringify(corps) });
      const d = await r.json();
      if (!analyser && msg.mode === "scan" && d && d.nouveau) notifier(msg);
      rep(d);
    } catch (e) { rep(null); }
  })();
  return true;
});
