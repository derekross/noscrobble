Feature: Settings and sign-in persist on Windows
  As a Windows user,
  I want my settings and my sign-in to survive restarts,
  so that noscrobble just works after a reboot without reconfiguring anything.

  # The app reads and writes settings and the signer session through a neutral
  # seam. On Linux that seam is cosmic-config (unchanged); on Windows it is a
  # per-user file store. App behaviour is identical either way.

  Rule: Settings persist across restarts

    Scenario: A changed setting is remembered
      Given Priya restricts publishing to "Spotify"
      And Priya turns publishing off
      When Priya restarts noscrobble
      Then publishing is still restricted to "Spotify"
      And publishing is still off

  Rule: The signer session persists and restores automatically

    Scenario: Sign-in survives a restart
      Given Priya has signed in with her phone signer
      When Priya restarts noscrobble
      Then noscrobble resumes without asking her to sign in again

  Rule: The sign-in secret is kept in the user's private profile

    @question
    # Open: Windows secret-at-rest hardening (DPAPI) is deferred. See OPEN-QUESTIONS.md (Q-session-secret)
    Scenario: The session is stored per-user, not shared
      Given Priya has signed in on a shared computer
      Then her session is stored in her own user profile
      And it is not readable from another user's account by default
