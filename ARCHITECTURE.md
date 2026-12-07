# Mainframe — Architecture & Design Blueprint

> **Vision :** Transformer Windows 11 en un poste de travail hybride **bare-metal + Cloud/Linux**, avec la réactivité clavier d'Hyprland, la fluidité organique d'Apple en GPU natif Rust (`wgpu` + DirectComposition + shaders SDF WGSL), et un support natif du multi-écran asymétrique (Paysage 240Hz + Portrait).

---

## 1. Améliorations Architecturales Majeures (100x par rapport au concept initial)

Le cahier des charges initial proposait plusieurs idées solides mais contenant des pièges critiques sur Windows 11. Voici les décisions d'architecture qui rendent **Mainframe** fiable, rapide et réellement utilisable au quotidien :

### A. Pourquoi on n'utilise PAS `IVirtualDesktopManager` pour le Dual-Workspace
- **Problème du design initial :** `IVirtualDesktopManager` COM dépend de `explorer.exe` (il casse dès qu'on remplace `Winlogon\Shell`) **et** il bascule **tous les écrans simultanément**. Sur un setup double écran (ex: Écran 1 Paysage 240Hz + Écran 2 Portrait 1080×1920), changer d'espace sur l'écran principal ne doit pas forcément effacer les logs, le terminal WSL2 ou Discord affichés sur l'écran vertical !
- **Solution Mainframe :** Un **moteur d'espaces virtuels autonome par moniteur** piloté directement par le WM Rust :
  - Chaque moniteur maintient ses propres espaces indépendants (ex: `Space 1: Forge / Crea`, `Space 2: Gaming`, `Space 3: Cloud / WSL`), tout en offrant un **Macro-Swap Global** instantané (`Alt+Tab` spatial / raccourci dédié) qui bascule le profil complet (*Créa/Jeux* ↔ *Cloud/Infra*) en **1 frame**.
  - Isolation des fenêtres via **`DWMWA_CLOAK`** (même mécanisme natif que Windows pour masquer sans minimiser ni casser le rendu GPU/DXGI des apps en arrière-plan), avec fallback automatique sur `ShowWindowAsync(SW_HIDE / SW_SHOWNA)` pour les fenêtres protégées.

### B. Stratégie « Shell Replacement » Sécurisée (`Overlay` vs `Shell`)
- **Piège Windows 11 :** Remplacer `HKLM\...\Winlogon\Shell` brutalement empêche `sihost.exe`, les boîtes de dialogue UWP/Modern, `ms-settings:`, et le systray de s'initialiser correctement.
- **Solution Mainframe (Double Mode Crash-Safe) :**
  1. **Mode `Overlay` (Par défaut — 1 clic GitHub-friendly) :**
     - Démarre par-dessus Windows sans toucher au registre.
     - Masque proprement la barre des tâches Windows (`Shell_TrayWnd` / `Shell_SecondaryTrayWnd`) tant que Mainframe est actif.
     - **Garantie anti-perte :** un garde RAII (`Drop`), un hook `SetConsoleCtrlHandler` et un `panic::set_hook` restaurent immédiatement la barre des tâches Windows si le processus est quitté ou crashe.
     - Réserve la zone haute pour la Top Bar liquide afin que les fenêtres tuilées ne passent jamais dessous.
  2. **Mode `Shell` (`mainframe shell install`) :**
     - Modifie uniquement la clé **utilisateur** (`HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon\Shell`) — jamais la clé machine globale — pour ne pas verrouiller les autres sessions.
     - Bootstrappe les services critiques Windows (`sihost.exe` si absents) sans lancer `explorer.exe`.
     - Raccourci d'urgence câblé en dur (`Ctrl+Alt+Shift+Backspace`) + commande CLI `mainframe shell restore` pour revenir à `explorer.exe` en < 1 seconde.

### C. GPU Natif Pur en Rust : `wgpu` + DirectComposition + WGSL SDF (au lieu de `egui` / `iced` / Tauri)
- **Pourquoi pas des fenêtres Win32 redimensionnées à chaque frame :** Appeler `SetWindowPos` à 120–240 Hz sur une fenêtre Acrylic DWM provoque du lag/stutter dans le compositeur DWM de Windows 11.
- **Solution Mainframe :**
  - **1 surface `DirectComposition` fixe par moniteur** (`WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE`) couvrant l'enveloppe haute maximale (ex: `width × 150px`), rendue via **`wgpu` (backend DirectX 12)** avec `DXGI_ALPHA_MODE_PREMULTIPLIED`.
  - **Click-through dynamique sans latence :** En dehors des capsules des 3 îlots, `WS_EX_TRANSPARENT` laisse passer 100 % des clics vers les fenêtres en dessous ; dès que le curseur survole l'enveloppe d'un îlot, l'interactivité s'active instantanément.
  - **Liquidité réelle par SDF en WGSL (`smin` polynomial) :** Les 3 îlots flottants et la *Dynamic Island* centrale sont dessinés au pixel par un shader WGSL de *Signed Distance Fields* avec fusion fluide (effet goutte/mercure), bordure spéculaire Apple 1 px éclairée par le haut, verre dépoli translucide et ombres portées douces.
  - **Physique à ressorts (Damped Harmonic Oscillator) 240 Hz à la demande :** Pas de boucle de rendu stupide à 100 % GPU : le moteur anime à la fréquence native de l'écran (240 Hz sur RTX 5060 Ti) uniquement quand un ressort est en mouvement, puis retombe à **0 % GPU / ~0 % CPU** dès que l'animation est stabilisée.

### D. Gestionnaire de Fenêtres Multi-Écran Asymétrique & Jeu Bare-Metal
- **Tiling Orientation-Aware (Paysage vs Portrait) :**
  - Sur un écran **Paysage** (`1920×1080`), l'arbre BSP découpe horizontalement en priorité (Master à gauche, Stack à droite).
  - Sur un écran **Portrait** (`1080×1920`, souvent décalé en coordonnées négatives comme `Y=-567`), l'arbre BSP découpe **verticalement** en priorité (Haut / Bas) pour éviter les colonnes étroites inutilisables.
- **Auto-Bypass Jeux Plein Écran / Anti-Cheat / VRR (240 Hz) :**
  - Dès qu'une fenêtre plein écran exclusif ou borderless couvre un moniteur (ex: jeu DX12/Vulkan), Mainframe met automatiquement en pause le tiling et masque l'overlay sur ce moniteur précis afin de préserver G-Sync/VRR et zéro latence bare-metal, tout en gardant la Top Bar et le tiling actifs sur l'autre écran !
- **Bordures & Coins Natifs DWM (0 surcharge) :**
  - Coloration de la bordure active (`DWMWA_BORDER_COLOR`) et coins arrondis Windows 11 (`DWMWA_WINDOW_CORNER_PREFERENCE`) appliqués nativement par DWM.
- **Règles intelligentes (`Auto-Float`) :**
  - Boîtes de dialogue (`WS_POPUP`), splash screens, utilitaires système (Calculatrice, TaskMgr), plugins audio/VST et modales de logiciels 3D passent automatiquement en flottant centré sans casser la grille BSP.

---

## 2. Architecture Modulaire du Workspace Cargo

```text
d:\Mainframe\
├── Cargo.toml                  # Workspace Rust
├── crates/
│   ├── mainframe-core/         # Modèle multi-écran, physique à ressorts, config TOML, états îlots
│   ├── mainframe-wm/           # Moteur Win32 Tiling/Floating, BSP orientation-aware, hooks, DWM cloak
│   ├── mainframe-sys/          # Télémétrie CPU/RAM, SMTC média WinRT, WSL2 bridge, Dual-Mode Shell
│   └── mainframe-render/       # Compositor GPU wgpu (DX12) + DirectComposition + shaders WGSL SDF + glyphon
└── src/                        # Binaire CLI `mainframe` (run, doctor, shell install/restore)
```

---

## 3. Direction Artistique « Liquid Obsidian Glass »

- **Palette & Surfaces :**
  - Verre fumé sombre (`#0B0E14` à `72%–82%` d'opacité) avec reflet spéculaire supérieur (`rgba(255, 255, 255, 0.14)` → `0.02`) et liseré d'accent dynamique selon le contexte :
    - **Forge / Créa & Jeux :** Ambre / Corail électrique (`#FF7A45` / `#FF4D6D`)
    - **Cloud / Linux & Infra :** Cyan / Émeraude glacée (`#22D3EE` / `#34D399`)
- **Top Bar en 3 Îlots Flottants (`8px` sous le bord supérieur) :**
  1. **Îlot Gauche (Identité & Contexte) :** Glyphe Mainframe + Badge Espace actif (`FORGE` / `CLOUD`) + Pilule Mode (`TILING` / `FLOAT`) + Indicateurs d'espaces du moniteur (`1 2 3`).
  2. **Îlot Central (Dynamic Notch / Island) :**
     - *Repos :* Pilule compacte affichant l'app focalisée ou le lecteur média SMTC (avec micro-onde audio animée) + statut WSL2/Conteneurs.
     - *Survol / Clic / Événement :* Déploiement élastique par ressort (`stiffness=320, damping=26`) révélant contrôles média (Play/Pause/Next), distros WSL actives et statut ressources, avec fusion SDF liquide d'une bulle satellite.
  3. **Îlot Droit (Système & Temps) :** CPU / RAM en barres minimalistes, profil énergétique (`PERF` / `BAL`), volume rapide, heure & date nettes.
- **Écran Secondaire (Compagnon Portrait) :**
  - Barre adaptée à la largeur étroite (`1080px`) : Îlot gauche (Espace & Mode de cet écran) + Îlot central/droit compact (Fenêtre active + Horloge/Métriques essentielles), respectant le décalage Y négatif (`-567px`) et le DPI du moniteur.
