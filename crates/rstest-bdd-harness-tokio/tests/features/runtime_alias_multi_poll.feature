Feature: Socket I/O through the Tokio harness

  Scenario: A client completes a handshake with a local server
    Given a local server that answers a handshake
    When the client completes the handshake
    Then the client received the server's answer
    And the server received the client's handshake
