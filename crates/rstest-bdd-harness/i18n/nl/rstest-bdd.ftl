step-error-missing-fixture = Ontbrekende fixture « { $name } » van type « { $ty } » voor stapfunctie « { $step } »
step-error-execution = Fout bij uitvoeren van stap « { $pattern } » via functie « { $function } »: { $message }
step-error-panic = Paniek in stap « { $pattern } », functie « { $function } »: { $message }
step-error-docstring-decode = Decoderen van docstring mislukt voor stap « { $pattern } » via functie « { $function } » met decoder « { $decoder } »: { $message }
step-keyword-parse-error = ongeldig stap-trefwoord: { $keyword }
unsupported-step-type = niet-ondersteund staptype: { $step_type }
placeholder-pattern-mismatch = patroon komt niet overeen
placeholder-invalid-placeholder = ongeldige placeholder-syntaxis: { $details }
placeholder-invalid-pattern = ongeldig stappatroon: { $pattern }
placeholder-syntax = ongeldige placeholder-syntaxis: { $details }
placeholder-syntax-detail = { $reason } bij byte { $position } (nulgebaseerd){ $suffix }
placeholder-syntax-suffix = voor placeholder « { $placeholder } »
step-context-ambiguous-override = Ambigue fixture-override: meer dan één fixture komt overeen met type_id { $type_id }. Override genegeerd.
panic-message-opaque-payload = <niet-debugbare panieklading van type { $type }>
assert-step-ok-panic = stap gaf een fout terug: { $error }
assert-step-err-success = stap is onverwacht geslaagd
assert-step-err-missing-substring = fout « { $display } » bevat « { $expected } » niet

assert-skip-not-skipped = verwachtte dat { $target } een overgeslagen resultaat zou registreren
assert-skip-missing-message = verwachtte dat { $target } een skip-bericht zou geven met '{ $expected }'
assert-skip-missing-substring = skip-bericht '{ $actual }' bevat niet '{ $expected }'
assert-skip-unexpected-message = verwachtte dat { $target } geen skip-bericht zou geven
assert-skip-flag-mismatch = verwachtte dat vlag '{ $flag }' van { $target } { $expected } zou zijn, maar het was { $actual }

execution-error-skip = Stap overgeslagen{ $has_message ->
    *[no] {""}
    [yes] : { $message }
}
execution-error-step-not-found = Stap niet gevonden op index { $index }: { $keyword } { $text } (feature: { $feature_path }, scenario: { $scenario_name })
execution-error-missing-fixtures = Stap « { $step_pattern } » (gedefinieerd in { $step_location }) vereist fixtures { $required }, maar de volgende ontbreken: { $missing }. Details van gevraagde fixtures: { $missing_requirements }. Beschikbare fixtures van scenario: { $available } { $has_suggestion ->
    [yes] Selecteer een scenario met harness-ondersteuning zodat rstest_bdd_harness_context wordt ingevoegd.
   *[no] {""}
} (feature: { $feature_path }, scenario: { $scenario_name })
execution-error-handler-failed = Stap gefaald op index { $index }: { $keyword } { $text } - { $error } (feature: { $feature_path }, scenario: { $scenario_name })

failure-context-at = op { $location }
failure-context-docstring-at = op { $location } (docstring)

failure-context-rule = regel: { $rule }
failure-context-scenario = scenario: { $scenario }
failure-context-example = voorbeeld: { $example }
failure-context-step = stap: { $keyword } { $step }
failure-context-docstring-relative = opmerking: regel en kolom van de decoder, indien gemeld, zijn relatief ten opzichte van de genormaliseerde, vervangen docstring-tekst
