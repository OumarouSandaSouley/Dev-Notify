# DevNotify Mobile — backlog d’implémentation

Projet Linear proposé. Tous les agents sont prioritaires au lancement. Cibles confirmées : Windows, iOS et Android, cloud géré et auto-hébergement, abonnements payants dès le lancement. Les sorties sont synchronisées par défaut après filtrage. Les décisions sensibles demandent réauthentification et confirmation explicite. Les sessions créées par DevNotify sont pilotables selon les interfaces natives, les sessions existantes sont prises en charge lorsque possible.

## M1 — Contrats et validation des intégrations

### 01 — Établir la matrice de capacités
**Priorité élevée**. Inventorier pour Codex, Antigravity, Cursor, GitHub Copilot et OpenCode les surfaces CLI, extension et desktop disponibles sous Windows. Tester les versions installées avec une fin de tour, une erreur et une permission réelle.
**Acceptation** — Matrice versionnée par surface avec observation, démarrage, reprise, message, interruption et approbation. Chaque capacité est marquée vérifiée, limitée ou indisponible avec preuve et solution de repli. Les cinq agents ont un test reproductible.

### 02 — Définir le protocole d’événements
**Priorité élevée**. Définir une enveloppe versionnée avec identifiants d’événement, appareil, session, tour, séquence, date et type. Inclure sorties, progression, fin, échec, interruption et permissions.
**Acceptation** — Schémas et exemples validés automatiquement, compatibilité des champs inconnus testée, déduplication et ordre documentés. Une fin de tour ne clôt pas nécessairement la session.

### 03 — Modéliser les commandes de contrôle
**Priorité élevée**. Définir démarrage, reprise, message, interruption et décision avec propriétaire, cible, échéance et clé d’idempotence.
**Acceptation** — Les états reçu, exécuté, refusé et expiré sont distingués. Tests de rejeu, cible modifiée et conflit avec une décision locale.

## M2 — Service Windows et commandes

### 04 — Instrumenter le runner Rust
**Priorité élevée**. Réutiliser `OutputSink` pour publier début, sortie et résultat sans ralentir le processus. Conserver stdin et codes de sortie.
**Acceptation** — Tests stdout/stderr concurrents, Unicode, échec et arrêt. Une panne réseau ne change pas le résultat de la commande.

### 05 — Créer le service local Windows
**Priorité élevée**. Ajouter un processus compagnon au démarrage de session avec IPC local authentifié et arrêt propre. Prévoir installation et désinstallation.
**Acceptation** — Une seule instance par utilisateur, accès limité au compte courant, reconnexion après redémarrage et diagnostic sans secrets.

### 06 — Ajouter une file durable et la synchronisation
**Priorité élevée**. Stocker les événements filtrés dans SQLite, transmettre par lots HTTPS et supprimer après acquittement durable.
**Acceptation** — Reprise après panne réseau et redémarrage, déduplication côté relais, limites disque et priorité aux événements terminaux. Aucun appel réseau bloquant dans le runner.

### 07 — Filtrer et borner les sorties
**Priorité élevée**. Masquer les secrets connus avant persistance et envoi, ajouter règles par projet et désactivation du cloud. Gérer fragments de secrets répartis sur plusieurs blocs.
**Acceptation** — Tests de jetons, mots de passe et chaînes multilignes, limites de taille et rétention configurables. L’interface explique les limites du filtrage.

### 08 — Afficher la progression
**Priorité moyenne**. Exploiter les signaux natifs lorsque disponibles et l’historique pour une estimation clairement étiquetée. Afficher activité et temps écoulé sans pourcentage fiable.
**Acceptation** — Aucun 100 % avant fin réelle, estimation absente sans base pertinente, dépassement de durée visible.

## M3 — Relais public et sécurité

### 09 — Déployer l’API et PostgreSQL
**Priorité élevée**. Implémenter sessions, événements paginés par curseur et commandes de contrôle. Ajouter migrations et validation des requêtes.
**Acceptation** — Tests d’isolation entre utilisateurs, événements idempotents, lecture après curseur et réponses d’erreur documentées.

### 10 — Authentifier et appairer les appareils
**Priorité élevée**. Intégrer OIDC, jetons courts, rotation et code d’appairage à usage unique. Stocker les secrets dans le coffre Windows.
**Acceptation** — Code expiré ou réutilisé refusé, révocation immédiate et accès croisé impossible. Aucun secret dans les logs.

### 11 — Transporter les commandes de contrôle
**Priorité élevée**. Mettre en place un canal sortant authentifié du poste, accusés et expiration. Autoriser uniquement les actions déclarées par l’adaptateur.
**Acceptation** — Pas de port entrant requis, rejeu sans double exécution, déconnexion et course locale gérées.

### 12 — Envoyer les notifications push
**Priorité élevée**. Enregistrer les jetons mobiles, envoyer les événements importants via Expo Push et traiter reçus, erreurs et jetons invalides.
**Acceptation** — Déduplication des alertes, contenu sensible absent de l’écran verrouillé, reprise de synchronisation après push perdu.

### 13 — Gérer quotas, rétention et suppression
**Priorité élevée**. Limiter débit, volume et appareils par offre. Ajouter suppression de compte et purge des sorties selon politique.
**Acceptation** — Tests de dépassement et d’accès croisé, suppression vérifiable et métriques sans contenu des sorties.

## M4 — Application mobile

### 14 — Initialiser React Native avec Expo
**Priorité élevée**. Créer navigation iOS/Android, environnement de développement et builds de test signés. Intégrer connexion et stockage sécurisé.
**Acceptation** — Connexion et déconnexion sur les deux plateformes, session expirée renouvelée ou redemandée, builds reproductibles.

### 15 — Créer la boîte de réception
**Priorité élevée**. Afficher sessions actives, terminées et en attente de décision avec filtres par appareil et agent.
**Acceptation** — États vide, hors ligne et erreur disponibles, pagination et actualisation sans doublons, navigation depuis un push.

### 16 — Créer la vue de session et sorties
**Priorité élevée**. Afficher événements ordonnés, sorties paginées, statut de synchronisation et progression estimée. Suivre le flux au premier plan.
**Acceptation** — Reconnexion depuis curseur, trous signalés, gros volumes sans blocage de l’interface et affichage des données expurgées.

### 17 — Créer les commandes mobiles
**Priorité élevée**. Ajouter démarrage, reprise, message et interruption selon les capacités annoncées. Afficher l’état de chaque commande.
**Acceptation** — Action indisponible expliquée, confirmation d’interruption et résultat vérifié côté poste. Aucun double envoi après reconnexion.

### 18 — Sécuriser les approbations mobiles
**Priorité élevée**. Présenter la demande native précise, son contexte et son expiration. Exiger réauthentification et confirmation explicite pour les actions à risque élevé.
**Acceptation** — Demande modifiée, expirée ou déjà résolue refusée. Décision unique liée à la requête et journal d’audit sans secrets.

## M5 — Adaptateurs des cinq agents

### 19 — Intégrer Codex
**Priorité élevée**. Prototyper hooks pour observation et app-server pour les sessions connectées. Vérifier le support des sessions existantes séparément.
**Acceptation** — Fin, erreur, permission et contrôle testés sur version documentée. Toute capacité non disponible est signalée dans le mobile. Référence : https://developers.openai.com/codex/app-server/

### 20 — Intégrer Antigravity
**Priorité élevée**. Tester hooks Windows et distinguer application, CLI, SDK et Remote Control. Vérifier les interfaces tierces documentées avant d’activer le pilotage.
**Acceptation** — Fin et permissions testées sur chaque surface disponible, limites de contrôle documentées et repli vers le client natif. Référence : https://antigravity.google/docs/features/

### 21 — Intégrer Cursor
**Priorité élevée**. Installer des hooks réversibles pour les événements de fin et d’outils. Vérifier séparément IDE et CLI et la disponibilité de décisions réelles.
**Acceptation** — Tests sur versions documentées, aucune confusion entre pré-exécution et demande de permission, contrôle désactivé sans interface fiable. Référence : https://cursor.com/blog/agent-best-practices

### 22 — Intégrer GitHub Copilot
**Priorité élevée**. Tester hooks CLI et surfaces d’extension disponibles, notamment notification et permissionRequest. Documenter les écarts de prise en charge.
**Acceptation** — Fin et permission vérifiées sur chaque surface, reprise et contrôle uniquement par interface autorisée. Référence : https://docs.github.com/en/copilot/reference/hooks-reference

### 23 — Intégrer OpenCode
**Priorité élevée**. Étudier API serveur et plugins pour événements, sessions et permissions. Sécuriser l’accès local et tester les versions compatibles.
**Acceptation** — Démarrage, message, interruption et décision testés lorsqu’exposés, port non public et authentification vérifiée. Référence : https://opencode.ai/docs/build/api

### 24 — Installer et retirer les adaptateurs
**Priorité élevée**. Détecter les outils, présenter les changements, fusionner les configurations sans écraser celles de l’utilisateur.
**Acceptation** — Installation idempotente, sauvegarde et désinstallation ciblée testées sur Windows. Versions et capacités visibles dans le compagnon.

## M6 — Commercialisation et exploitation

### 25 — Mettre en place les abonnements
**Priorité élevée**. Choisir le prestataire et les canaux de paiement compatibles avec les boutiques mobiles. Modéliser offres, droits, renouvellement et annulation.
**Acceptation** — Paiement de test, webhook signé et idempotent, expiration et restauration des achats vérifiés. Les droits sont contrôlés côté serveur.

### 26 — Livrer le cloud géré
**Priorité élevée**. Déployer API, base, TLS et sauvegardes avec métriques, alertes et procédure d’incident. Définir budgets et quotas.
**Acceptation** — Restauration testée, secrets gérés hors dépôt, charge de référence mesurée et retour arrière documenté.

### 27 — Livrer l’auto-hébergement
**Priorité élevée**. Fournir Docker Compose, configuration OIDC, migrations, proxy TLS et documentation des notifications et paiements.
**Acceptation** — Installation sur instance vierge, mise à jour et restauration testées. Documenter les différences de services externes et de facturation.

### 28 — Valider la sécurité et la qualité de lancement
**Priorité élevée**. Faire une revue des frontières de confiance, tests de bout en bout sur les cinq agents, appareils mobiles et Windows. Préparer procédures de support et confidentialité.
**Acceptation** — Tests d’accès croisé, rejeu, secrets, perte réseau et courses réussis. Liste des capacités réellement prises en charge publiée avant lancement.

## Dépendances et décisions ouvertes

M1 précède les contrats de contrôle et les adaptateurs. M2 et M3 peuvent avancer ensemble après le protocole. M4 dépend des API de M3. Les cinq issues d’intégration ont la même priorité. M6 dépend des parcours de paiement et de sécurité validés.

À décider avec le produit — prix et limites des offres, fournisseur d’identité et de paiement, durée de rétention, région cloud et budget, définition des actions à risque élevé, portée de la collaboration d’équipe. Aucun calendrier ni responsable n’est imposé avant validation.
