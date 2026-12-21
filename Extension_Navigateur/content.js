// Scan en temps réel de la page (Facebook, Instagram, X, LinkedIn et sites d'emploi) :
// repère les annonces et les envoie à Search.
(() => {
  const SEL = '[role="article"], article';
  const SEL_SECOURS = 'div[aria-posinset], [data-pagelet^="FeedUnit"]';   // si Facebook change sa structure
  const MOTIF = /\/(posts|permalink|videos?|reels?|p|status)\/|story_fbid|feed\/update/;

  // Sites d'emploi (3.2) : chaque offre est repérée par la forme de son lien (plus stable que la
  // mise en page), la carte = le plus grand bloc autour du lien qui ne contient pas d'autre offre.
  // « detail » : description complète quand une offre est ouverte (page ou panneau de droite).
  // « entreprise » : nom de l'entreprise dans la carte, envoyé comme auteur.
  // « fiche » (3.3) : la page de chaque offre de la liste est lue en arrière-plan, sans clic.
  const SITES = [
    { hote: /(^|\.)linkedin\.com$/,
      offre: /\/jobs\/view\/\d+|[?&]currentJobId=\d+/,
      canon: (u) => { const m = u.match(/\/jobs\/view\/(\d+)|[?&]currentJobId=(\d+)/); return m ? "https://www.linkedin.com/jobs/view/" + (m[1] || m[2]) + "/" : null; },
      posts: 'div.feed-shared-update-v2, [data-urn^="urn:li:activity"]',
      detail: '.jobs-description__content, .jobs-search__job-details--container, .job-view-layout',
      entreprise: '.artdeco-entity-lockup__subtitle, .job-card-container__primary-description, .update-components-actor__title, .job-details-jobs-unified-top-card__company-name' },
    { hote: /(^|\.)indeed\.[a-z.]+$/, fiche: true,
      offre: /\/viewjob\?|[?&]v?jk=[0-9a-f]+|\/rc\/clk\?|\/pagead\/clk\?/,
      canon: (u) => { const m = u.match(/[?&]v?jk=([0-9a-f]+)/); return m ? location.origin + "/viewjob?jk=" + m[1] : null; },
      detail: '#jobDescriptionText, .jobsearch-JobComponent',
      entreprise: '[data-testid="company-name"], .companyName, [data-company-name]' },
    { hote: /(^|\.)hellowork\.com$/, fiche: true,
      offre: /\/emplois\/\d+\.html/,
      canon: (u) => { const m = u.match(/\/emplois\/(\d+)\.html/); return m ? "https://www.hellowork.com/fr-fr/emplois/" + m[1] + ".html" : null; },
      detail: '[data-truncate-text-target="content"], #description, main section',
      entreprise: '[data-cy="companyName"], .tw-typo-s, p.tw-typo-s' },
    { hote: /(^|\.)francetravail\.fr$/, fiche: true,
      offre: /\/offres\/recherche\/detail\/[0-9A-Z]+|\/offre\/[0-9A-Z]+/,
      canon: (u) => { const m = u.match(/\/(?:detail|offre)\/([0-9A-Z]+)/); return m ? "https://candidat.francetravail.fr/offres/recherche/detail/" + m[1] : null; },
      detail: '#detailOffreVolet, .modal-details, [itemprop="description"], .description',
      numero: /(?:offre\s*n\s*[°o]|n\s*[°o]\s*(?:de\s*l['’]\s*)?offre|r[ée]f[ée]rence\s*(?:de\s*l['’]\s*offre)?)\s*:?\s*([0-9][0-9A-Z]{5,8})\b/i,
      entreprise: '.subtext, .media-heading-title, [itemprop="hiringOrganization"]' },
    { hote: /(^|\.)welcometothejungle\.com$/, fiche: true,
      offre: /\/companies\/[^/]+\/jobs\/[^/?#]+/,
      canon: (u) => { const m = u.match(/\/companies\/([^/]+)\/jobs\/([^/?#]+)/); return m ? "https://www.welcometothejungle.com/fr/companies/" + m[1] + "/jobs/" + m[2] : null; },
      detail: '[data-testid="job-section-description"], [data-testid="job-section-profile"], main article',
      entreprise: '[data-testid="job-card-company-name"], [data-testid="search-results-list-item-wrapper"] span' },
  ];
  const SITE = SITES.find((s) => s.hote.test(location.hostname)) || null;
  const etat = { actif: false, scannees: 0, envoyees: 0, hors: false, mort: false, vus: 0, erreur: "" };
  const envoi = (m) => Promise.race([chrome.runtime.sendMessage(m), new Promise((_, no) => setTimeout(() => no(new Error("délai dépassé")), 8000))]);
  const envoyes = new Map();       // lien -> dernier nombre de réponses envoyé
  let pastille = null, point = null, texteP = null, anim = null, occupe = false, pos = null, glisse = false, attenteClic = null;

  const sig = (s) => { let h = 0; for (let i = 0; i < Math.min(s.length, 400); i++) h = (h * 31 + s.charCodeAt(i)) | 0; return h; };

  // Une seule instance par page. Après un rechargement de l'extension, le script d'avant reste
  // dans la page avec ses étiquettes et ses marques (data-search-sig) : sans ce ménage, les cartes
  // « déjà vues » ne seraient jamais réanalysées par la nouvelle version.
  const instance = Math.random().toString(36).slice(2);
  const racine = document.documentElement;
  racine.dataset.searchInstance = instance;
  const remplacee = () => racine.dataset.searchInstance !== instance;
  document.querySelectorAll("[data-search-sig]").forEach((a) => { nettoyer(a); delete a.dataset.searchSig; });
  const masque = document.createElement("style");   // pastille d'une ancienne instance (elle se ré-affiche seule)
  masque.textContent = `div[title^="Clic : activer"]:not([data-search-pastille="${instance}"]){display:none!important}`;
  (document.head || racine).appendChild(masque);

  function placer(x, y) {              // place la pastille sans qu'elle sorte de la fenêtre
    if (!pastille) return null;
    const x2 = Math.min(Math.max(0, x), Math.max(0, innerWidth - pastille.offsetWidth));
    const y2 = Math.min(Math.max(0, y), Math.max(0, innerHeight - pastille.offsetHeight));
    pastille.style.left = x2 + "px"; pastille.style.top = y2 + "px"; pastille.style.right = "auto";
    return { x: x2, y: y2 };
  }
  function replacer() { if (pastille) { pastille.style.left = "auto"; pastille.style.right = "14px"; pastille.style.top = "10px"; } }

  function debutGlisse(ev) {           // clic gauche maintenu + déplacement
    if (ev.button !== 0) return;
    const r = pastille.getBoundingClientRect(), dx = ev.clientX - r.left, dy = ev.clientY - r.top, x0 = ev.clientX, y0 = ev.clientY;
    let bouge = false;
    const deplacer = (e2) => {
      if (!bouge && Math.hypot(e2.clientX - x0, e2.clientY - y0) < 5) return;   // petit tremblement = simple clic
      bouge = true; glisse = true; pastille.style.cursor = "grabbing";
      pos = placer(e2.clientX - dx, e2.clientY - dy);
    };
    const fin = () => {
      removeEventListener("pointermove", deplacer, true); removeEventListener("pointerup", fin, true);
      pastille.style.cursor = "grab";
      if (bouge && pos) chrome.storage.local.set({ pos });                      // position mémorisée pour toutes les pages
      setTimeout(() => { glisse = false; }, 0);                                  // le « clic » qui suit le relâchement est ignoré
    };
    addEventListener("pointermove", deplacer, true); addEventListener("pointerup", fin, true);
    ev.preventDefault();
  }

  function dessiner() {
    if (!document.body) return;
    if (remplacee()) {                     // une instance plus récente a pris la main : on s'efface
      etat.mort = true;
      if (pastille) { pastille.remove(); pastille = null; }
      return;
    }
    if (!pastille) {
      pastille = document.createElement("div");
      pastille.dataset.searchPastille = instance;
      point = document.createElement("span");
      texteP = document.createElement("span");
      point.style.cssText = "display:inline-block;width:10px;height:10px;border-radius:50%;margin-right:8px;vertical-align:middle";
      pastille.append(point, texteP);
      pastille.style.cssText = "position:fixed;top:10px;right:14px;z-index:2147483647;background:#0a0a0b;border:1px solid;" +
        "border-radius:999px;padding:7px 14px;font:13px Arial,sans-serif;cursor:grab;user-select:none;touch-action:none";
      pastille.title = "Clic : activer / désactiver · Maintiens le clic gauche et glisse : déplacer · Double-clic : replacer";
      pastille.onclick = () => {          // le basculement attend un instant : un double-clic ne doit pas activer / désactiver
        if (glisse) { glisse = false; return; }
        clearTimeout(attenteClic);
        attenteClic = setTimeout(() => { if (!etat.mort) chrome.storage.local.set({ actif: !etat.actif }); }, 250);
      };
      pastille.ondblclick = () => { clearTimeout(attenteClic); pos = null; chrome.storage.local.remove("pos"); replacer(); };
      pastille.addEventListener("pointerdown", debutGlisse);
    }
    if (!pastille.isConnected) document.body.appendChild(pastille);
    let couleur, texte;
    if (etat.mort) { couleur = "#e5803f"; texte = "Search : recharge la page (F5)"; }
    else if (!etat.actif) { couleur = "#e0566b"; texte = "Search OFF"; }
    else if (etat.hors) { couleur = "#e5803f"; texte = "Search ON · Search n'est pas lancé"; }
    else if (etat.erreur) { couleur = "#e5803f"; texte = "Search ON · erreur : " + etat.erreur; }
    else { couleur = "#2ecc8f"; texte = "Search ON · " + etat.vus + " posts vus · " + etat.scannees + " analysés · " + etat.envoyees + " envoyés"; }
    pastille.style.color = pastille.style.borderColor = couleur;
    point.style.background = couleur;
    texteP.textContent = texte;
    if (pos) placer(pos.x, pos.y);                  // la pastille change de largeur : on la garde dans la fenêtre
    if (etat.actif && !etat.hors && !etat.mort) {
      if (!anim) anim = point.animate([{ opacity: 1 }, { opacity: 0.25 }, { opacity: 1 }], { duration: 1400, iterations: Infinity });
    } else if (anim) { anim.cancel(); anim = null; }
  }

  function cfgChange(v) {            // configuration de Search modifiée (exclusions, types...) : on ré-analysera toute la page
    if (v === undefined || etat.cfgv === v) return;
    const premiere = etat.cfgv === undefined;
    etat.cfgv = v;
    if (!premiere) document.querySelectorAll("[data-search-sig]").forEach((a) => { delete a.dataset.searchSig; });
  }

  const NB = "(\\d{1,3}(?:[\\s\\u00a0.]\\d{3})+|\\d+(?:[.,]\\d+)?)(?:\\s?([kKmM]))?";
  const valeur = (num, suf) => {
    let v = /^\d{1,3}(?:[\s\u00a0.]\d{3})+$/.test(num) ? parseInt(num.replace(/[\s\u00a0.]/g, ""), 10) : parseFloat(num.replace(",", "."));
    if (suf) v *= /k/i.test(suf) ? 1000 : 1e6;
    return Math.round(v);
  };
  // Nombre de réponses / commentaires de la publication ; null = pas d'information sur ce réseau
  function reponses(art, texte) {
    const btn = art.querySelector('[data-testid="reply"]');                    // X (Twitter)
    if (btn) {
      const m = (btn.getAttribute("aria-label") || btn.textContent || "").trim().match(new RegExp("^" + NB));
      return m ? valeur(m[1], m[2]) : 0;
    }
    const m = texte.match(new RegExp(NB + "\\s*(?:commentaires?|comments?|r[ée]ponses?|replies)", "i"));  // Facebook, Instagram
    if (m) return valeur(m[1], m[2]);
    return /facebook\.com$/.test(location.hostname) ? 0 : null;                // Facebook n'affiche rien quand il y en a 0
  }

  // ---- date de publication ----
  const MOIS = { janvier: 0, fevrier: 1, mars: 2, avril: 3, mai: 4, juin: 5, juillet: 6, aout: 7, septembre: 8, octobre: 9, novembre: 10, decembre: 11,
    january: 0, february: 1, march: 2, april: 3, may: 4, june: 5, july: 6, august: 7, september: 8, october: 9, november: 10, december: 11,
    janv: 0, fevr: 1, avr: 3, juil: 6, sept: 8, oct: 9, nov: 10, dec: 11, jan: 0, feb: 1, mar: 2, apr: 3, jun: 5, jul: 6, aug: 7, sep: 8 };
  const JOURS = { dimanche: 0, lundi: 1, mardi: 2, mercredi: 3, jeudi: 4, vendredi: 5, samedi: 6, lun: 1, mar: 2, mer: 3, jeu: 4, ven: 5, sam: 6, dim: 0, mon: 1, tue: 2, wed: 3, thu: 4, fri: 5, sat: 6, sun: 0, sunday: 0, monday: 1, tuesday: 2, wednesday: 3,
    thursday: 4, friday: 5, saturday: 6 };
  const deux = (n) => String(n).padStart(2, "0");
  const fmtDate = (d) => d.getFullYear() + "-" + deux(d.getMonth() + 1) + "-" + deux(d.getDate()) + " " + deux(d.getHours()) + ":" + deux(d.getMinutes());

  // « 3 min », « Hier à 14:32 », « 12 novembre à 14:32 », « Yesterday at 2:30 PM »... -> Date, ou null
  function lireDate(brut, maintenant) {
    if (!brut) return null;
    const t = brut.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/\u00a0/g, " ")
      .replace(/^il y a\s+/, "").replace(/[·•]/g, " ").replace(/\s+/g, " ").trim();
    const now = maintenant || new Date();
    const ilya = (ms) => new Date(now.getTime() - ms);
    let m;
    if (/^(a l'instant|maintenant|just now|now)$/.test(t)) return now;
    if ((m = t.match(/^(\d+)\s*(?:s|sec|secondes?|seconds?)$/))) return ilya(m[1] * 1000);
    if ((m = t.match(/^(\d+)\s*(?:min|mn|minutes?|m)$/))) return ilya(m[1] * 60000);
    if ((m = t.match(/^(\d+)\s*(?:h|hr|hrs|heures?|hours?)$/))) return ilya(m[1] * 3600000);
    if ((m = t.match(/^(\d+)\s*(?:j|jours?|d|days?)$/))) return ilya(m[1] * 86400000);
    if ((m = t.match(/^(\d+)\s*(?:sem|semaines?|w|weeks?)\.?$/))) return ilya(m[1] * 7 * 86400000);
    if ((m = t.match(/^(\d+)\s*(?:mois|mo|months?)\.?$/))) return ilya(m[1] * 30 * 86400000);      // « il y a 2 mois » (LinkedIn)
    if ((m = t.match(/^(\d+)\s*(?:ans?|annees?|y|yr|years?)\.?$/))) return ilya(m[1] * 365 * 86400000);
    const heure = (d, s) => {          // applique « 14:32 », « 14h32 », « 2:30 pm »
      const h = s && s.match(/(\d{1,2})\s*[:h]\s*(\d{2})\s*(am|pm)?/);
      if (!h) { d.setHours(0, 0, 0, 0); return d; }             // jour connu, heure inconnue
      let hh = parseInt(h[1], 10);
      if (h[3] === "pm" && hh < 12) hh += 12;
      if (h[3] === "am" && hh === 12) hh = 0;
      d.setHours(hh, parseInt(h[2], 10), 0, 0);
      return d;
    };
    if ((m = t.match(/^(?:hier|yesterday)(?:\s+(?:a|at))?\s*(.*)$/))) { const d = new Date(now); d.setDate(d.getDate() - 1); return heure(d, m[1]); }
    if ((m = t.match(/^(?:aujourd'?hui|today)(?:\s+(?:a|at))?\s*(.*)$/))) return heure(new Date(now), m[1]);
    if ((m = t.match(/^([a-z]+)\.?(?:\s+(?:a|at))?\s*(\d{1,2}\s*[:h]\s*\d{2}\s*(?:am|pm)?)?$/)) && JOURS[m[1]] !== undefined) {
      const d = new Date(now);
      let delta = (d.getDay() - JOURS[m[1]] + 7) % 7;
      if (delta === 0) delta = 7;
      d.setDate(d.getDate() - delta);
      return heure(d, m[2]);
    }
    let jour, mois, an, reste;
    if ((m = t.match(/^(\d{1,2})\s+([a-z]+)\.?(?:,?\s+(\d{4}))?(?:\s+(?:a|at)\s*(.*))?$/)) && MOIS[m[2]] !== undefined) { jour = +m[1]; mois = MOIS[m[2]]; an = m[3]; reste = m[4]; }
    else if ((m = t.match(/^([a-z]+)\.?\s+(\d{1,2})(?:,?\s+(\d{4}))?(?:\s+(?:a|at)\s*(.*))?$/)) && MOIS[m[1]] !== undefined) { jour = +m[2]; mois = MOIS[m[1]]; an = m[3]; reste = m[4]; }
    if (jour) {
      const d = new Date(an ? +an : now.getFullYear(), mois, jour, 0, 0, 0, 0);
      if (!an && d > now) d.setFullYear(d.getFullYear() - 1);
      return heure(d, reste);
    }
    return null;
  }

  const affPub = (p) => { const auj = fmtDate(new Date()).slice(0, 10); return p.slice(0, 10) === auj ? p.slice(11) : p.slice(8, 10) + "/" + p.slice(5, 7) + " " + p.slice(11); };

  // Heure de PUBLICATION de la publication (pas l'heure à laquelle on l'a vue) : « 2026-11-22 14:32 » ou null
  function datePost(art, texte) {
    try {
      const tm = art.querySelector("time[datetime]");                            // X, Instagram : date exacte
      if (tm) { const d = new Date(tm.getAttribute("datetime")); if (!isNaN(d)) return fmtDate(d); }
      const ut = art.querySelector("[data-utime]");                              // ancien Facebook
      if (ut) { const d = new Date(parseInt(ut.getAttribute("data-utime"), 10) * 1000); if (!isNaN(d)) return fmtDate(d); }
      for (const a of art.querySelectorAll("a[href]")) {                         // Facebook : le lien daté de la publication
        if (!MOTIF.test(a.href)) continue;
        for (const brut of [a.getAttribute("aria-label"), a.getAttribute("title"), a.textContent]) {
          const d = lireDate((brut || "").trim().slice(0, 60));
          if (d) return fmtDate(d);
        }
      }
      for (const el of [...art.querySelectorAll("[aria-label],[title]")].slice(0, 60)) {   // n'importe quel élément daté
        const d = lireDate(((el.getAttribute("aria-label") || el.getAttribute("title")) || "").trim().slice(0, 60));
        if (d) return fmtDate(d);
      }
      for (const ligne of (texte || "").split("\n").slice(0, 8)) {               // lignes d'en-tête : « Julie Martin · 3 min », « Hier à 14:32 »
        for (const part of ligne.split(/[·•|]/)) {
          const d = lireDate(part.trim().slice(0, 40));
          if (d) return fmtDate(d);
        }
      }
    } catch (e) { /* ignoré */ }
    return null;
  }
  // ---- fin date de publication ----

  function auteur(art) {            // nom + lien du profil de l'auteur de la publication
    try {
      if (SITE && art.dataset.searchOffre !== undefined) {                              // site d'emploi : l'entreprise
        const e = art.querySelector(SITE.entreprise) || (art.dataset.searchDetail !== undefined ? document.querySelector(SITE.entreprise) : null);
        return { nom: e ? (e.innerText || e.textContent || "").replace(/\s+/g, " ").trim().slice(0, 60) : "", profil: "" };
      }
      const x = art.querySelector('[data-testid="User-Name"]');                          // X
      if (x) {
        const a = x.querySelector("a[href]");
        return { nom: (x.innerText || x.textContent || "").split("\n")[0].split("@")[0].split("·")[0].trim().slice(0, 60), profil: a ? a.href : "" };
      }
      const h = art.querySelector("h2, h3, h4") || art.querySelector("header");          // Facebook / Instagram
      if (h) {
        const a = h.matches("a[href]") ? h : h.querySelector("a[href]");
        return { nom: (h.textContent || "").replace(/\s+/g, " ").split("·")[0].replace(/(?:Facebook\s*){2,}/g, "").trim().slice(0, 60), profil: a ? a.href : "" };
      }
    } catch (e) { /* ignoré */ }
    return { nom: "", profil: "" };
  }

  function lire(art, sel) {   // texte de la publication seule (sans les commentaires ni nos étiquettes)
    const w = document.createTreeWalker(art, NodeFilter.SHOW_TEXT, {
      acceptNode: (n) => {
        const p = n.parentElement;
        if (!p || p.closest(".search-tag")) return NodeFilter.FILTER_REJECT;
        return p.closest(sel) === art ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT;
      },
    });
    const parts = [];
    let prec = null;
    while (w.nextNode()) {            // on garde les retours à la ligne entre blocs (utile pour lire une grille tarifaire)
      const n = w.currentNode, b = n.parentElement.closest("div,p,li,h1,h2,h3,h4,h5,h6");
      parts.push((prec && b !== prec ? "\n" : " ") + n.nodeValue);
      prec = b;
    }
    return parts.join("").replace(/(?:Facebook[ \t]*){2,}/g, " ").replace(/[ \t\u00a0]+/g, " ").replace(/\s*\n\s*/g, "\n").trim();
  }

  const lien = (art, texte) => {
    if (SITE && art.dataset.searchDetail !== undefined) {                                      // offre ouverte
      return art.dataset.searchUrl;
    }
    const offre = SITE && art.dataset.searchOffre !== undefined;
    const motif = offre ? SITE.offre : MOTIF;
    const a = [...art.querySelectorAll("a[href]")].find((x) => motif.test(x.href)) || (art.matches("a[href]") && motif.test(art.href) ? art : null);
    if (a && offre) return SITE.canon(a.href) || sansParametres(a.href);
    if (a) return a.href;
    // Publication LinkedIn sans lien visible : son identifiant donne son adresse.
    const urn = art.closest('[data-urn^="urn:li:activity:"]') || art.querySelector('[data-urn^="urn:li:activity:"]');
    if (urn) return "https://www.linkedin.com/feed/update/" + urn.dataset.urn + "/";
    return location.href.split("#")[0] + "#search-" + sig(texte);
  };

  // ---- sites d'emploi ----
  const sansParametres = (u) => u.split("#")[0].replace(/[?&](trk|tracking|refId|trackingId|from|utm_[a-z]+|tk|vjs|advn|xkcb|sjdu)=[^&]*/g, "");
  const cleOffre = (a) => SITE.canon(a.href) || sansParametres(a.href);

  // Cartes d'offres : pour chaque lien d'offre, le plus grand bloc parent qui ne contient pas d'autre offre.
  function cartesOffres() {
    const cartes = new Set();
    for (const a of document.querySelectorAll("a[href]")) {
      if (!SITE.offre.test(a.href)) continue;
      const cle = cleOffre(a);
      let el = a, carte = null;
      for (let i = 0; i < 9 && el.parentElement && el.parentElement !== document.body; i++) {
        const p = el.parentElement;
        const autre = [...p.querySelectorAll("a[href]")].some((x) => SITE.offre.test(x.href) && cleOffre(x) !== cle);
        if (autre) break;
        el = p;
        if ((el.innerText || "").length >= 60) carte = el;
      }
      if (carte) { carte.dataset.searchOffre = ""; cartes.add(carte); }
    }
    return [...cartes];
  }

  // Offre ouverte (page de l'offre ou panneau de détail) : sa description complète.
  // Bloc de description : sélecteurs essayés dans leur ordre de priorité (querySelector avec une
  // liste rendrait le premier dans l'ordre de la page — sur France Travail, l'aide du formulaire).
  function blocDetail(doc) {
    for (const s of SITE.detail.split(",")) {
      const el = doc.querySelector(s.trim());
      if (el && (el.textContent || "").trim().length >= 120) return el;
    }
    return null;
  }

  // Adresse propre de l'offre ouverte : celle de la page, sinon un lien d'offre dans le panneau,
  // sinon son numéro écrit dedans. Sans elle, l'offre ne pourrait pas être rouverte depuis Search.
  function urlDetail(d) {
    const page = SITE.canon(location.href);
    if (page) return page;
    const a = [...d.querySelectorAll("a[href]")].find((x) => SITE.offre.test(x.href));
    if (a) return SITE.canon(a.href) || sansParametres(a.href);
    const m = SITE.numero ? (d.innerText || "").match(SITE.numero) : null;
    return m ? SITE.canon("/detail/" + m[1]) : null;
  }

  function detailOffre() {
    const d = blocDetail(document);
    if (!d || (d.innerText || "").length < 120) return [];
    const url = urlDetail(d);
    if (!url) {                                   // panneau sans adresse d'offre : sa carte dans la liste suffit
      delete d.dataset.searchDetail;
      delete d.dataset.searchOffre;
      return [];
    }
    d.dataset.searchOffre = "";
    d.dataset.searchDetail = "";
    d.dataset.searchUrl = url;
    return [d];
  }

  function texteBloc(el) {
    const clone = el.cloneNode(true);
    clone.querySelectorAll(".search-tag, script, style, svg, button").forEach((x) => x.remove());
    return (clone.innerText || clone.textContent || "").replace(/[ \t ]+/g, " ").replace(/\s*\n\s*/g, "\n").trim();
  }

  // Blocs à analyser sur un site d'emploi (publications LinkedIn comprises).
  function blocsSite() {
    const posts = SITE.posts ? [...document.querySelectorAll(SITE.posts)].filter((p) => !(p.parentElement && p.parentElement.closest(SITE.posts))) : [];
    return [...detailOffre(), ...cartesOffres(), ...posts];
  }

  // Fiches lues sans clic (3.3) : une carte de la liste ne montre que le titre, le lieu et le
  // contrat, trop peu pour que Search la juge pertinente. La page de l'offre (même site, mêmes
  // cookies) est lue en arrière-plan, une à la fois, et sa description complète est analysée.
  const fiches = new Map();          // lien de l'offre -> Promise<{ texte, entreprise, publie } | null>
  let derniereFiche = 0;

  // Texte d'un élément avec un retour à la ligne entre les blocs (sans mise en page : page lue hors écran).
  function texteNoeud(el) {
    const c = el.cloneNode(true);
    c.querySelectorAll("script, style, svg, button, noscript, template").forEach((x) => x.remove());
    c.querySelectorAll("br, p, div, li, h1, h2, h3, h4, h5, h6, tr, section").forEach((x) => x.append("\n"));
    return (c.textContent || "").replace(/[ \t\u00a0]+/g, " ").replace(/\s*\n\s*/g, "\n").trim();
  }
  const texteHtml = (html) => texteNoeud(new DOMParser().parseFromString(String(html || ""), "text/html").body);

  // Offre décrite pour Google (JSON-LD JobPosting), présente sur ces quatre sites.
  function jobPosting(doc) {
    const chercher = (o) => {
      if (!o || typeof o !== "object") return null;
      if (Array.isArray(o)) { for (const x of o) { const r = chercher(x); if (r) return r; } return null; }
      const t = o["@type"];
      if (t === "JobPosting" || (Array.isArray(t) && t.includes("JobPosting"))) return o;
      return chercher(o["@graph"]);
    };
    for (const s of doc.querySelectorAll('script[type="application/ld+json"]')) {
      try { const r = chercher(JSON.parse(s.textContent || "")); if (r) return r; } catch (e) { /* bloc illisible : suivant */ }
    }
    return null;
  }

  function extraireFiche(doc) {
    const jp = jobPosting(doc);
    if (jp && jp.description) {
      const org = jp.hiringOrganization;
      const entreprise = String((typeof org === "string" ? org : org && org.name) || "").replace(/\s+/g, " ").trim().slice(0, 60);
      const lieux = [].concat(jp.jobLocation || []).map((l) => l && l.address && (l.address.addressLocality || l.address.postalCode)).filter(Boolean);
      const d = jp.datePosted ? new Date(jp.datePosted) : null;
      const texte = [jp.title, [entreprise, ...lieux].filter(Boolean).join(" · "), texteHtml(jp.description)].filter(Boolean).join("\n");
      return { texte, entreprise, publie: d && !isNaN(d) ? fmtDate(d) : null };
    }
    const el = blocDetail(doc);                                                  // pas de JSON-LD : le bloc de description
    const texte = el ? texteNoeud(el) : "";
    if (texte.length < 120) return null;
    const e = doc.querySelector(SITE.entreprise);
    return { texte, entreprise: e ? (e.textContent || "").replace(/\s+/g, " ").trim().slice(0, 60) : "", publie: null };
  }

  function lireFiche(url) {
    if (!fiches.has(url)) {
      if (fiches.size >= 400) fiches.delete(fiches.keys().next().value);       // les plus anciennes d'abord
      fiches.set(url, (async () => {
        const attente = 500 - (Date.now() - derniereFiche);                       // sans marteler le site
        if (attente > 0) await new Promise((r) => setTimeout(r, attente));
        derniereFiche = Date.now();
        const c = new AbortController();
        const t = setTimeout(() => c.abort(), 8000);
        try {
          const r = await fetch(url, { credentials: "include", signal: c.signal });
          if (!r.ok) return null;
          return extraireFiche(new DOMParser().parseFromString(await r.text(), "text/html"));
        } catch (e) {
          return null;                                                          // page refusée (anti-robot…) : on garde la carte
        } finally { clearTimeout(t); }
      })());
    }
    return fiches.get(url);
  }
  // ---- fin sites d'emploi ----

  function nettoyer(art) {
    art.style.outline = art.style.outlineOffset = art.style.opacity = "";
    art.querySelectorAll(".search-tag").forEach((t) => t.remove());
  }

  // Publication écartée : un contour rouge, jamais de transparence (une carte estompée faisait un
  // voile blanc sur la page, parfois sur toute l'offre ouverte).
  function marquerExclu(art) { art.style.outline = "2px dashed #e0566b"; art.style.outlineOffset = "-2px"; }

  function etiquette(art, texte, couleur) {
    if (getComputedStyle(art).position === "static") art.style.position = "relative";
    const b = document.createElement("div");
    b.className = "search-tag";
    b.textContent = texte;
    b.style.cssText = "position:absolute;bottom:6px;right:6px;z-index:50;background:#0a0a0b;color:" + couleur + ";border:1px solid " +
      couleur + ";border-radius:8px;padding:4px 10px;font:12px Arial,sans-serif;pointer-events:none";
    art.appendChild(b);
  }

  async function traiter(art, texte, fiche) {        // fiche : page de l'offre lue sans clic (sites d'emploi), ou null
    const pub = (fiche && fiche.publie) || datePost(art, texte);
    const u = lien(art, texte);                    // adresse envoyée aussi à l'analyse : Search sait de quel site vient l'offre
    const r = await envoi({ type: "analyser", texte: texte.slice(0, 4000), publie: pub, url: u });
    if (!r || !r.ok) { etat.hors = true; return false; }
    etat.hors = false;
    cfgChange(r.cfgv);
    etat.scannees++;
    nettoyer(art);
    if (r.exclu) { marquerExclu(art); etiquette(art, "Search · exclu : " + r.exclu, "#e0566b"); return true; }
    if (!r.pertinent) return true;
    art.style.outline = "2px solid #2ecc8f";
    art.style.outlineOffset = "-2px";
    const info = [r.type !== "—" ? r.type : "", r.tarif].filter(Boolean).join(" · ");
    const rep = reponses(art, texte);
    const aut = auteur(art);
    if (!aut.nom && fiche) aut.nom = fiche.entreprise;
    const dernier = envoyes.get(u);
    if (!dernier || (rep !== null && rep !== dernier.rep) || (pub && !dernier.pub)) {
      const d = await envoi({ type: "ajouter", mode: "scan", url: u, titre: texte.slice(0, 120).replace(/\s+/g, " "),
                                                   texte: texte.slice(0, 4000), score: r.score, info, reponses: rep, auteur: aut.nom, profil: aut.profil, publie: pub });
      if (!d) { etat.hors = true; return false; }
      if (d.ok && !d.exclu) { envoyes.set(u, { rep, pub: pub || (dernier && dernier.pub) }); if (d.nouveau) etat.envoyees++; }
      if (d.exclu) {                                // refusée à l'enregistrement (ex. offre d'emploi hors vidéo)
        nettoyer(art);
        marquerExclu(art);
        etiquette(art, "Search · exclu : " + d.exclu, "#e0566b");
        return true;
      }
    }
    etiquette(art, ["✓ Search", info, pub ? "publié " + affPub(pub) : "heure ?"].filter(Boolean).join(" · "), "#2ecc8f");
    return true;
  }

  async function scan() {
    if (remplacee()) { dessiner(); return; }
    if (!etat.actif || etat.mort || occupe) return;
    occupe = true;
    try {
      etat.erreur = "";
      let n = 0;
      let sel = SEL, liste;
      if (SITE) liste = blocsSite();
      else {
        liste = [...document.querySelectorAll(sel)];
        if (!liste.length) { sel = SEL_SECOURS; liste = [...document.querySelectorAll(sel)]; }
      }
      etat.vus = liste.length;
      for (const art of liste) {
        if (!SITE && art.parentElement && art.parentElement.closest(sel)) continue;      // commentaires
        const texte = SITE ? texteBloc(art) : lire(art, sel);
        if (texte.length < 20) continue;
        const s = String(sig(texte));
        if (art.dataset.searchSig === s) continue;
        let fiche = null, complet = texte;
        if (SITE && SITE.fiche && art.dataset.searchOffre !== undefined) {
          if (art.dataset.searchDetail === undefined) {                          // carte d'offre : sa page complète
            const u = lien(art, texte);
            if (!u.includes("#search-")) fiche = await lireFiche(u);
            if (fiche) complet = texte + "\n" + fiche.texte;
          } else if (SITE.canon(location.href) && jobPosting(document)) {        // page de l'offre : sa description officielle
            fiche = extraireFiche(document);
            if (fiche) complet = fiche.texte;
          }
        }
        if (!(await traiter(art, complet, fiche))) break;                        // Search pas lancé : on réessaiera
        art.dataset.searchSig = s;
        if (++n >= 6) break;
      }
      chrome.runtime.sendMessage({ type: "stats", envoyees: etat.envoyees }).catch(() => {});
    } catch (e) {
      if (/context invalidated/i.test(String(e && e.message))) etat.mort = true;
      else etat.erreur = String((e && e.message) || e).slice(0, 60);
    } finally {
      occupe = false;
      dessiner();
    }
  }

  function appliquer(v) {
    etat.actif = v === true;
    if (!etat.actif) {
      document.querySelectorAll("[data-search-sig]").forEach((a) => { nettoyer(a); delete a.dataset.searchSig; });
      etat.scannees = etat.envoyees = 0;
      try { chrome.runtime.sendMessage({ type: "stats", envoyees: 0 }).catch(() => {}); } catch (e) { /* ignoré */ }
    }
    dessiner();
    if (etat.actif) scan();
  }

  let t = null;
  const planifier = () => { if (!t) t = setTimeout(() => { t = null; scan(); }, 900); };
  chrome.storage.local.get(["actif", "pos"], (d) => { appliquer(d.actif); if (d.pos) { pos = d.pos; placer(pos.x, pos.y); } });
  addEventListener("resize", () => { if (pos) placer(pos.x, pos.y); });
  chrome.storage.onChanged.addListener((c, z) => {
    if (z !== "local") return;
    if (c.actif) appliquer(c.actif.newValue);
    if (c.pos) { pos = c.pos.newValue || null; if (pos) placer(pos.x, pos.y); else replacer(); }
  });
  new MutationObserver(planifier).observe(document.documentElement, { childList: true, subtree: true });
  addEventListener("scroll", planifier, { passive: true, capture: true });
  setInterval(() => { dessiner(); scan(); }, 2000);
  const ping = () => {      // « je suis là » vers Search toutes les 5 s (même sur OFF) : sert au diagnostic
    try {
      chrome.runtime.sendMessage({ type: "ping", actif: etat.actif, vus: etat.vus, page: location.hostname })
        .then((r) => { if (r && etat.actif) cfgChange(r.cfgv); }).catch(() => {});
    } catch (e) { /* ignoré */ }
  };
  setInterval(ping, 5000);
  setTimeout(ping, 800);
})();
