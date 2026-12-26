# DevNotify mobile et agents — plan de conception

Statut : cadrage en cours. Choix confirmés : produit public multi-utilisateurs, pilotage des sessions depuis le mobile, iOS et Android avec une base commune. Agents prioritaires : Codex, Antigravity, Cursor, GitHub Copilot et OpenCode. La couverture exacte dépend des prototypes par surface.

Autres choix confirmés : Windows au lancement, cloud géré et auto-hébergement, sessions lancées via DevNotify et sessions existantes quand cela est possible. Les sorties transitent par défaut dans le cloud avec filtrage. Prévoir des réglages de désactivation et informer clairement l’utilisateur lors de l’activation.

## Objectif et périmètre proposé

Recevoir sur téléphone les fins de commandes et de tours d’agents, les erreurs et les demandes d’autorisation. Consulter les sessions, leur activité et les sorties récentes. Cible confirmée : produit public multi-utilisateurs, plusieurs machines, iOS et Android. La progression des commandes est estimée lorsque des données existent. Pour les agents, afficher les étapes observées et le temps écoulé sans inventer de pourcentage.

Le pilotage fait partie de la cible produit. Prévoir démarrage, reprise, envoi de messages, interruption et décisions d’autorisation lorsque l’interface officielle le permet. L’approbation distante et les commandes de contrôle sont livrées par capacité validée. La collaboration d’équipe et l’accès aux conversations complètes restent à décider.

## État du dépôt

- `devnotify-core` exécute les commandes, relaie stdout/stderr, conserve un extrait d’échec et stocke les exécutions dans SQLite.
- `devnotify emit` et les événements de tâches offrent un point d’entrée pour les intégrations. Le terminal et le compagnon Tauri présentent déjà un historique local.
- Le calcul d’estimation existe en bibliothèque, sans branchement à l’affichage en direct. Les flux sont redirigés par des pipes, avec des limites pour les programmes nécessitant un terminal.
- Les notifications natives et Telegram existent. Préserver le fonctionnement local et les codes de sortie si le réseau échoue.

## Architecture proposée

1. Un agent local DevNotify sur chaque ordinateur reçoit les événements du runner et des adaptateurs. Il normalise les données, applique la politique de confidentialité et conserve une file durable SQLite.
2. Une connexion HTTPS sortante authentifiée transmet les événements à un relais. Aucun port entrant ouvert sur le poste. Un canal de retour authentifié sert aux décisions si la capacité est activée.
3. Le relais stocke les événements autorisés par utilisateur et appareil, déduplique et envoie les notifications push. Il expose une API de sessions et un flux temps réel pour le premier plan.
4. L’application React Native avec Expo présente une boîte de réception, les sessions et une vue de sortie paginée. À l’ouverture, elle synchronise depuis un curseur même si le push a été perdu. Les notifications ne transportent pas les logs.
5. Réutiliser Rust pour le cœur et le service local. Évaluer un petit service Rust asynchrone pour le relais, séparé du chemin synchrone du CLI. PostgreSQL est proposé pour un service public, SQLite peut suffire au prototype personnel. Valider hébergement et budget avant de figer le stockage.

Pour le produit public, prévoir une identité utilisateur avec un fournisseur OIDC, des jetons courts et une rotation des sessions. Séparer les autorisations des appareils des sessions mobiles. API proposée : appairage et révocation des appareils, liste des sessions, lecture des événements après curseur, envoi de commandes et suivi de leur résultat. Un flux SSE au premier plan peut compléter la synchronisation. Expo Push est un candidat pour le MVP, avec vérification des reçus et traitement des jetons invalides. Les push restent des signaux de réveil, sans garantie de livraison.

## Contrat d’événements proposé

Versionner une enveloppe avec `schema_version`, `event_id`, `device_id`, `session_id`, `run_id`, `source`, `type`, `occurred_at`, `sequence`, `payload`. Les identifiants sont opaques et uniques. Prévoir `run.started`, `run.output`, `run.progress`, `run.completed`, `run.failed`, `run.interrupted`, `approval.requested`, `approval.resolved`, `approval.expired`. Un tour terminé peut être suivi d’un nouveau tour dans la même session.

Les sorties ont un numéro de séquence, un canal et une taille bornée. Le relais acquitte après persistance, et l’agent réessaie avec délai exponentiel et aléa. Dédupliquer par identifiant, gérer les événements désordonnés et signaler les trous après rétention. Regrouper les sorties, limiter le débit et conserver les événements terminaux en priorité. Ne jamais bloquer le processus enfant sur un appel réseau.

## Intégrations

| Source | Stratégie | Limite à vérifier |
| --- | --- | --- |
| Commandes | Instrumenter le runner et réutiliser `OutputSink` | Pas de pourcentage fiable sans signal du programme ; estimation historique étiquetée |
| Codex | Hooks de fin et de permission pour observation ; app-server pour une session explicitement connectée | App-server fournit des requêtes de décision pour les clients qu’il dessert ; ne pas présumer pouvoir intercepter une session desktop existante |
| Cursor | Hooks de fin et d’outils selon surface et version | Vérifier séparément IDE et CLI ; une action avant outil ne prouve pas qu’une permission est demandée |
| GitHub Copilot | Hooks de cycle de vie et notifications selon surface | Vérifier les événements de permission et leur disponibilité dans chaque client |
| Antigravity | Hooks locaux pour observation ; étudier Remote Control officiel et SDK séparément | Remote Control existe pour App et CLI ; aucune API tierce de contrôle des sessions existantes confirmée dans les sources consultées |
| OpenCode | Étudier serveur/API, événements, permissions et plugins | Valider les routes et versions, l’authentification et la reprise des sessions dans chaque client |

### Matrice des capacités

Pour chaque couple agent et surface, enregistrer la version testée et les capacités `observe`, `start`, `resume`, `message`, `interrupt`, `approve`. Une capacité inconnue reste désactivée dans l’interface. Tester la session lancée par DevNotify et la session déjà ouverte séparément. Pour Antigravity, distinguer le SDK des interfaces de l’application. Éviter l’automatisation de l’interface graphique et la lecture de bases privées comme fondation du produit.

### Contrôle et isolation multi-utilisateurs

Les commandes de contrôle portent un identifiant, un propriétaire, un appareil, une session, une échéance et une clé d’idempotence. Le service local vérifie la portée et les transmet à l’interface native autorisée. Un accusé distingue reçu, exécuté et refusé. Une interruption cible un tour précis. Les messages distants sont attribués à l’utilisateur authentifié. Les décisions sont atomiques et expirent en cas de déconnexion ou de résolution locale. Le relais applique systématiquement l’isolation des données par propriétaire, avec tests d’accès croisé. Prévoir quotas, limitation de débit, suppression de compte et rotation des secrets.

Installer les hooks sur demande avec sauvegarde, fusion des configurations et désinstallation ciblée. Ne pas modifier les réglages existants silencieusement. Les adaptateurs transmettent des événements au service local et rendent la réponse neutre attendue par l’agent. Tester les formats sur des versions réelles et afficher les capacités détectées.

## Autorisations distantes

Par défaut, une demande avertit et invite à revenir au client d’origine. Pour les surfaces compatibles, lier la décision à une requête native précise, son contenu et son expiration. Afficher l’action et sa portée avant confirmation. Exiger une session authentifiée, une confirmation explicite et, selon le risque, une réauthentification. Une réponse est à usage unique, vérifiée côté poste et journalisée. Refuser les demandes expirées, modifiées, déjà résolues ou venant d’un autre appareil. En cas de panne, conserver le comportement natif ; aucune approbation automatique. Ne pas élargir les permissions permanentes.

## Confidentialité et sécurité

- Appairage par code éphémère à usage unique, révocation des appareils, secrets dans le trousseau système et TLS. Contrôle d’accès par propriétaire sur chaque ressource.
- Par défaut, sorties filtrées avant envoi au cloud. Prévoir des règles par projet, une désactivation du transfert, des limites de taille et de rétention. Masquer les secrets avant stockage ou envoi ; le filtrage ne garantit pas une détection exhaustive.
- Push générique pour les actions sensibles, sans commande ni contenu privé sur l’écran verrouillé. Notifications et décisions traçables sans stocker de secrets. Définir suppression, rétention et export avant ouverture publique.
- Le texte des logs et des agents est une donnée non fiable. Ne jamais l’exécuter ou en déduire une autorisation. Limiter taille, fréquence et accès aux journaux.

## Jalons et critères d’acceptation

1. **Décisions et prototypes** — confirmer les agents, plateformes, hébergement et niveau d’autorisation. Tester fin et permission sur chaque surface ; documenter les versions et les limites.
2. **Événements locaux** — enveloppe versionnée, adaptateur runner, file durable et tests de reprise. Vérifier stdout/stderr, concurrence, caractères Unicode, arrêt et absence d’impact sur le code de sortie.
3. **Relais et mobile** — appairage, API, synchronisation et push de fin/erreur. Tester téléphone verrouillé, application au premier plan, réseau coupé, doublons, jetons expirés et révocation.
4. **Agents** — intégrer d’abord les agents retenus, puis les surfaces suivantes. Tester fin de tour, échec, interruption et permission réelle. Dédupliquer les notifications répétées et distinguer les sous-agents.
5. **Progression et sorties** — vue de session avec suivi des sorties autorisées, historique paginé et indication de fraîcheur. Tester les limites de rétention et la suppression. Estimation uniquement avec un historique pertinent.
6. **Décisions distantes** — prototype sur une interface officielle compatible, tests de course entre ordinateur et mobile, expiration, rejeu, perte réseau et révocation. Mise en service après revue de sécurité.
7. **Distribution** — tests Windows, builds mobiles signés, observabilité sans contenu sensible, procédure de désinstallation et documentation. Tester une installation auto-hébergée avec migrations, sauvegardes et restauration.

### Déploiement

Maintenir une même image du relais pour cloud géré et auto-hébergement. Fournir Docker Compose avec PostgreSQL et configuration OIDC, TLS via le reverse proxy de l’installateur, migrations versionnées et contrôle de santé. Le cloud géré ajoute exploitation, quotas et suivi des coûts. Tester les notifications mobiles et l’association des appareils à une instance choisie. Les identifiants de push restent côté serveur.

## Sources consultées

- [Codex app-server](https://developers.openai.com/codex/app-server/) et [hooks Codex](https://developers.openai.com/docs/hooks)
- [Claude Code hooks](https://code.claude.com/docs/en/hooks)
- [GitHub Copilot hooks](https://docs.github.com/en/copilot/reference/hooks-reference)
- [Expo push](https://docs.expo.dev/push-notifications/overview/) et [fiabilité des envois](https://docs.expo.dev/push-notifications/sending-notifications/)
- [FCM types de messages](https://firebase.google.com/docs/cloud-messaging/customize-messages/set-message-type)
- [Antigravity fonctionnalités et Remote Control](https://antigravity.google/docs/features/?app=antigravity), [permissions](https://antigravity.google/docs/permissions/), [SDK hooks](https://antigravity.google/docs/sdk/lifecycle/)
- [OpenCode API](https://opencode.ai/docs/build/api), [plugins](https://opencode.ai/docs/build/plugins/server/), [permissions](https://opencode.ai/docs/permissions/)
- [Cursor hooks et exemple officiel](https://cursor.com/blog/agent-best-practices)

Les interfaces et comportements des agents évoluent. Vérifier les versions réellement installées avant de promettre une capacité.
