Feature: Signing in with a phone signer
  As a privacy-conscious Nostr user,
  I want to sign in without my keys touching this machine,
  so that noscrobble can publish on my behalf while my identity key stays on my phone.

  # Sign-in happens in the popup and reuses the existing remote-signer flow.

  Background:
    Given Priya has the noscrobble popup open

  Rule: Signed-out users are offered both sign-in paths

    Scenario: The sign-in options are presented
      Given Priya is signed out
      Then she is offered a QR code to scan with her phone signer
      And she is offered a way to paste a bunker link instead

  Rule: Scanning the QR code signs the user in

    Scenario: A phone signer connects via the QR code
      Given Priya is signed out
      When Priya scans the QR code with her phone signer and approves the connection
      Then Priya is signed in
      And her account is shown in the popup

    Scenario: A sign-in QR code that is never scanned can be refreshed
      Given Priya is shown a sign-in QR code
      When the QR code is not scanned in time
      Then Priya is offered a fresh QR code

  Rule: Pasting a bunker link signs the user in

    Scenario: A valid bunker link connects
      Given Priya has a valid bunker link from her signer
      When Priya pastes the bunker link
      Then Priya is signed in

    Scenario: An invalid bunker link is rejected
      Given Priya pastes text that is not a valid bunker link
      Then she is told the link is not valid
      And she remains signed out

  Rule: Signing out removes the session

    Scenario: Signing out clears the status and the saved session
      Given Priya is signed in and publishing
      When Priya signs out
      Then her published status is cleared
      And her saved session is removed
      And she is offered the sign-in options again
