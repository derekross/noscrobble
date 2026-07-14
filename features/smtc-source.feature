Feature: Now-playing from Windows media sessions
  As a Windows Nostr user who listens to music in different apps,
  I want noscrobble to detect whatever I am currently playing,
  so that my status reflects my real listening without me configuring each app.

  # On Windows the now-playing source is SMTC (System Media Transport Controls).
  # It produces the same now-playing reading the rest of the app already consumes,
  # so nothing downstream depends on which platform it came from.

  Background:
    Given Priya is running noscrobble on Windows

  Rule: Only a change in what is playing produces a new reading

    Scenario: An unchanged session produces nothing new
      Given Priya's playback has not changed since the last reading
      Then noscrobble reports no new now-playing state

    Scenario: A new song is reported when it starts
      Given Priya was playing "Idioteque"
      When Priya's player moves on to "Everything In Its Right Place"
      Then noscrobble reports the new song as now-playing

  Rule: An active session becomes a now-playing reading

    Scenario: A playing session is reported with its details
      Given Spotify is playing "Idioteque" by "Radiohead" from "Kid A"
      Then noscrobble reports "Radiohead - Idioteque" as now-playing
      And the album is recorded as "Kid A"

    Scenario: A paused session is known but not treated as playing
      Given Spotify has "Idioteque" loaded but paused
      Then noscrobble knows about "Idioteque" but does not treat it as playing

  Rule: Sessions with nothing to report are ignored

    Scenario: A stopped app yields nothing
      Given a media app is open but stopped
      Then noscrobble reports no now-playing from that app

    Scenario: No media anywhere yields an empty reading
      Given nothing on Priya's machine is playing or paused
      Then noscrobble reports an empty now-playing state

  Rule: Track length is used when trustworthy and treated as unknown otherwise

    # A trustworthy length feeds the existing expiration; an unknown length falls
    # back to the shared default expiry. There is no Windows-specific expiry logic.

    Scenario: A trustworthy length is captured
      Given Spotify reports a track length of 5 minutes 23 seconds
      Then noscrobble records the length as 5 minutes 23 seconds

    @question
    # Open: what counts as a "trustworthy" SMTC timeline. See OPEN-QUESTIONS.md (Q-length-threshold)
    Scenario: An unusable length is treated as unknown
      Given YouTube Music in Chrome reports no usable track length
      Then noscrobble records the length as unknown
      And the status expiry falls back to the shared default

  Rule: Each session is labelled with a recognisable player name

    Scenario: A known app gets a friendly name
      Given the playing app is one noscrobble recognises
      Then noscrobble labels the player with its friendly name

    Scenario: An unrecognised app keeps its raw identifier
      Given the playing app is not one noscrobble recognises
      Then noscrobble labels the player with the app's raw identifier

  Rule: A partial reading corrects itself rather than blocking

    @question
    # Open: accept a transient half-populated reading vs debounce. See OPEN-QUESTIONS.md (Q-metadata-trickle)
    Scenario: Details that arrive late are filled in on the next reading
      Given a song's title is known before its artist is
      Then noscrobble reports the song with what it has
      And the artist is filled in once it becomes available
