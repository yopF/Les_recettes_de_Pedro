// Mise en page des fiches recettes du livre.
//
// Le Markdown reste simple et lisible dans Git ; ce script reconnaît sa
// structure (photo, encadré « Source / Pour / Préparation… », section
// « Ingrédients », titres « Étape N ») et ajoute :
//   - des pastilles pour les informations pratiques ;
//   - un sélecteur de portions qui recalcule les quantités ;
//   - des ingrédients à cocher pendant qu'on cuisine ;
//   - des numéros d'étapes en cercle.
(function () {
    "use strict";

    var main = document.querySelector("#content main") || document.querySelector("main");
    if (!main) return;

    function norm(t) {
        return (t || "").normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase().trim();
    }

    var h1 = main.querySelector("h1");
    var titresH2 = Array.prototype.slice.call(main.querySelectorAll("h2"));
    var hIngredients = titresH2.filter(function (h) {
        return norm(h.textContent).indexOf("ingredient") === 0;
    })[0];
    if (!h1 || !hIngredients) return; // accueil, catégorie, recette à venir

    main.classList.add("recette");

    // ----- Photo -----
    var apresTitre = h1.nextElementSibling;
    if (apresTitre && apresTitre.tagName === "P" && apresTitre.querySelector("img") &&
        apresTitre.textContent.trim() === "") {
        apresTitre.classList.add("photo");
    }

    // ----- Encadré d'informations -----
    var LIBELLES = /^(Pour|Préparation|Repos|Cuisson)\s*:/;
    var encadre = Array.prototype.slice.call(main.querySelectorAll("blockquote")).filter(function (b) {
        return b.compareDocumentPosition(hIngredients) & Node.DOCUMENT_POSITION_FOLLOWING &&
            /(Source|Pour|Préparation|Repos|Cuisson)\s*:/.test(b.textContent);
    })[0];

    var portionsBase = null;
    var infos = document.createElement("div");
    infos.className = "infos-recette";

    if (encadre) {
        Array.prototype.slice.call(encadre.children).forEach(function (p) {
            var texte = p.textContent.trim();
            if (/^Source\s*:/.test(texte)) {
                var s = p.cloneNode(true);
                s.className = "source";
                infos.appendChild(s);
            } else if (LIBELLES.test(texte)) {
                var ligne = document.createElement("div");
                ligne.className = "pastilles";
                texte.split("·").forEach(function (morceau) {
                    var i = morceau.indexOf(":");
                    if (i < 0) return;
                    var libelle = morceau.slice(0, i).trim();
                    var valeur = morceau.slice(i + 1).trim();
                    if (libelle === "Pour") {
                        var n = parseInt(valeur, 10);
                        if (n > 0) portionsBase = { n: n, unite: valeur.replace(/^\s*\d+\s*/, "") };
                    }
                    var pastille = document.createElement("span");
                    pastille.className = "pastille";
                    pastille.innerHTML = '<span class="libelle"></span><span class="v"></span>';
                    pastille.firstChild.textContent = libelle.toLowerCase();
                    pastille.lastChild.textContent = valeur;
                    ligne.appendChild(pastille);
                });
                infos.appendChild(ligne);
            } else if (texte) {
                var a = document.createElement("div");
                a.className = "alerte";
                a.innerHTML = p.innerHTML;
                infos.appendChild(a);
            }
        });
        encadre.replaceWith(infos);
    } else {
        var ref = main.querySelector("p.photo") || h1;
        ref.insertAdjacentElement("afterend", infos);
    }

    // ----- Ingrédients -----
    var lignes = [];
    var el = hIngredients.nextElementSibling;
    while (el && !/^H[12]$/.test(el.tagName)) {
        if (el.tagName === "UL") {
            el.classList.add("ingredients");
            Array.prototype.slice.call(el.children).forEach(function (li) { lignes.push(li); });
        } else if (el.tagName === "P") {
            var f = el.querySelector("strong, em");
            if (f && f.textContent.trim() === el.textContent.trim()) el.classList.add("groupe");
        }
        el = el.nextElementSibling;
    }

    lignes.forEach(function (li) {
        li.addEventListener("click", function (e) {
            if (e.target.closest("a")) return;
            li.classList.toggle("coche");
        });
    });

    if (lignes.length) {
        var decocher = document.createElement("button");
        decocher.className = "decocher";
        decocher.type = "button";
        decocher.textContent = "tout décocher";
        decocher.addEventListener("click", function () {
            lignes.forEach(function (li) { li.classList.remove("coche"); });
        });
        var pDecocher = document.createElement("p");
        pDecocher.style.textAlign = "right";
        pDecocher.appendChild(decocher);
        (el ? el : main.lastElementChild).insertAdjacentElement(el ? "beforebegin" : "afterend", pDecocher);
    }

    // ----- Quantités -----
    // Une quantité est un nombre en début de ligne, ou suivi d'une unité.
    var NOMBRE = /(\d+(?:[.,]\d+)?(?:\/\d+)?|[½¼¾])/g;
    var UNITE = /^\s*(?:à\s*\d+(?:[.,]\d+)?\s*)?(?:kg|mg|gr?|cl|ml|dl|l|litres?|c\.?\s?à\s?[sc]\.?|càs|càc|cs|cc|cuill)(?![a-zà-ÿ])/i;

    function valeurDe(t) {
        if (t === "½") return 0.5;
        if (t === "¼") return 0.25;
        if (t === "¾") return 0.75;
        if (t.indexOf("/") > 0) {
            var p = t.split("/");
            return parseFloat(p[0]) / parseFloat(p[1]);
        }
        return parseFloat(t.replace(",", "."));
    }

    function format(v) {
        if (v >= 100) return String(Math.round(v / 5) * 5);
        if (v >= 10) return String(Math.round(v));
        var q = Math.round(v * 4) / 4;
        if (q === 0) q = 0.25;
        var entier = Math.floor(q);
        var reste = q - entier;
        var frac = reste === 0.25 ? "¼" : reste === 0.5 ? "½" : reste === 0.75 ? "¾" : "";
        if (!entier) return frac;
        return String(entier) + frac;
    }

    var quantites = [];
    lignes.forEach(function (li) {
        var marcheur = document.createTreeWalker(li, NodeFilter.SHOW_TEXT);
        var noeuds = [];
        while (marcheur.nextNode()) noeuds.push(marcheur.currentNode);
        var debut = true;
        noeuds.forEach(function (noeud) {
            var texte = noeud.nodeValue;
            var frag = document.createDocumentFragment();
            var dernier = 0;
            var m;
            NOMBRE.lastIndex = 0;
            while ((m = NOMBRE.exec(texte))) {
                var enTete = debut && texte.slice(0, m.index).trim() === "";
                var avecUnite = UNITE.test(texte.slice(m.index + m[0].length));
                // un nombre collé à une lettre (« T55 ») n'est pas une quantité
                var colle = m.index > 0 && /[A-Za-zÀ-ÿ]/.test(texte.charAt(m.index - 1));
                if ((enTete || avecUnite) && !colle) {
                    frag.appendChild(document.createTextNode(texte.slice(dernier, m.index)));
                    var span = document.createElement("span");
                    span.className = "qte";
                    span.textContent = m[0];
                    span.dataset.base = String(valeurDe(m[0]));
                    span.dataset.texte = m[0];
                    frag.appendChild(span);
                    quantites.push(span);
                    dernier = m.index + m[0].length;
                }
                debut = false;
            }
            if (texte.trim()) debut = false;
            if (dernier > 0) {
                frag.appendChild(document.createTextNode(texte.slice(dernier)));
                noeud.parentNode.replaceChild(frag, noeud);
            }
        });
    });

    if (quantites.length) {
        var facteurs = [0.5, 1, 1.5, 2, 3, 4];
        var etat = portionsBase ? portionsBase.n : 1;
        var bloc = document.createElement("div");
        bloc.className = "portions";
        bloc.innerHTML =
            '<button type="button" aria-label="Moins">−</button>' +
            '<span class="valeur"></span><button type="button" aria-label="Plus">+</button>' +
            '<span class="unite"></span>';
        var boutons = bloc.querySelectorAll("button");
        var affichage = bloc.querySelector(".valeur");
        var unite = bloc.querySelector(".unite");
        if (!portionsBase) bloc.insertAdjacentHTML("afterbegin", "<span>Quantités</span>");

        var majQuantites = function () {
            var facteur = portionsBase ? etat / portionsBase.n : etat;
            affichage.textContent = portionsBase ? String(etat) : "×" + format(etat);
            unite.textContent = portionsBase ? portionsBase.unite : "";
            quantites.forEach(function (q) {
                if (facteur === 1) {
                    q.textContent = q.dataset.texte;
                    q.classList.remove("modifiee");
                } else {
                    q.textContent = format(parseFloat(q.dataset.base) * facteur);
                    q.classList.add("modifiee");
                }
            });
        };
        boutons[0].addEventListener("click", function () {
            if (portionsBase) { if (etat > 1) etat--; }
            else { var i = facteurs.indexOf(etat); if (i > 0) etat = facteurs[i - 1]; }
            majQuantites();
        });
        boutons[1].addEventListener("click", function () {
            if (portionsBase) { etat++; }
            else { var i = facteurs.indexOf(etat); if (i < facteurs.length - 1) etat = facteurs[i + 1]; }
            majQuantites();
        });
        majQuantites();

        if (portionsBase) {
            // Remplace la pastille « Pour » par le sélecteur.
            var pastillePour = Array.prototype.slice.call(infos.querySelectorAll(".pastille")).filter(function (p) {
                return p.firstChild.textContent === "pour";
            })[0];
            if (pastillePour) {
                pastillePour.lastChild.replaceWith(bloc);
            } else {
                infos.appendChild(bloc);
            }
        } else {
            var porteur = document.createElement("div");
            porteur.appendChild(bloc);
            infos.appendChild(porteur);
        }
    }

    // ----- Étapes -----
    Array.prototype.slice.call(main.querySelectorAll("h3, h4")).forEach(function (h) {
        var m = h.textContent.trim().match(/^[ÉEé]tapes?\s*(\d+\s*(?:bis|ter)?)\s*[:\-–]?\s*(.*)$/i);
        if (!m) return;
        var bloc = document.createElement("div");
        bloc.className = "etape-bloc";
        var texte = document.createElement("div");
        texte.className = "etape-texte";
        if (m[2]) {
            var st = document.createElement("div");
            st.className = "sous-titre";
            st.textContent = m[2].replace(/^[(\s]+|[)\s]+$/g, "");
            texte.appendChild(st);
        }
        h.parentNode.insertBefore(bloc, h);
        var suivant = h.nextElementSibling;
        while (suivant && !/^H[1-4]$/.test(suivant.tagName)) {
            var apres = suivant.nextElementSibling;
            texte.appendChild(suivant);
            suivant = apres;
        }
        h.classList.add("etape");
        h.innerHTML = '<span class="num"></span>';
        h.firstChild.textContent = m[1];
        h.setAttribute("aria-label", "Étape " + m[1]);
        bloc.appendChild(h);
        bloc.appendChild(texte);
    });
})();
