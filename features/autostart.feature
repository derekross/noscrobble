Feature: Start at login on Windows
  As a Windows user,
  I want noscrobble to start when I log in,
  so that my now-playing is shared without me remembering to launch it.

  # Start-at-login is a toggle in the popup. It does not require an installer
  # or administrator rights.

  Rule: Start-at-login is an opt-in the user controls

    Scenario: Enabling start-at-login
      Given Priya has noscrobble open
      When Priya enables start-at-login
      Then noscrobble will launch automatically the next time she logs in

    Scenario: Disabling start-at-login
      Given Priya previously enabled start-at-login
      When Priya disables start-at-login
      Then noscrobble no longer launches automatically at login

  Rule: An auto-started instance resumes silently

    Scenario: Resuming after login
      Given Priya enabled start-at-login and signed in earlier
      When Priya logs in to Windows
      Then noscrobble starts in the tray and resumes without asking her to sign in again
