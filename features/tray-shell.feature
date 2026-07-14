Feature: System-tray presence on Windows
  As a Windows user,
  I want noscrobble to live quietly in the system tray,
  so that it is always running and one click away without cluttering my taskbar.

  # The tray icon has a minimal right-click menu, and a rich popup that holds
  # every control, mirroring the Linux panel popup.

  Background:
    Given noscrobble is running in Priya's system tray

  Rule: The tray icon reflects publishing state

    Scenario: The icon is active while publishing
      Given Priya is signed in and publishing
      Then the tray icon shows the active indicator

    Scenario: The icon is idle when publishing is off
      Given Priya has turned publishing off
      Then the tray icon shows the stopped indicator

    Scenario: The icon is idle when signed out
      Given Priya is signed out
      Then the tray icon shows the stopped indicator

  Rule: The popup holds every control, mirroring the Linux popup

    Scenario: The popup exposes the same controls as on Linux
      When Priya opens the noscrobble popup
      Then she can toggle publishing, choose which player counts, and manage her account
      And she can see what is now playing

  Rule: Control changes take effect immediately

    Scenario: Turning publishing off clears the status at once
      Given Priya is publishing "Radiohead - Idioteque"
      When Priya turns publishing off
      Then her published status is cleared immediately

    Scenario: Restricting the player takes effect without a restart
      Given Priya is publishing from any player
      When Priya restricts publishing to "Spotify"
      Then only Spotify playback is published from then on

  Rule: Quitting cleans up

    Scenario: Quitting clears the published status
      Given Priya is publishing "Radiohead - Idioteque"
      When Priya quits noscrobble
      Then her published status is cleared before the app exits

  Rule: The popup behaves like a panel popup

    @question
    # Open: popup anchoring and focus-loss dismissal near the tray. See OPEN-QUESTIONS.md (Q-popup-anchor)
    Scenario: The popup dismisses when Priya turns away from it
      Given Priya has the popup open
      When Priya turns her attention elsewhere
      Then the popup closes on its own
