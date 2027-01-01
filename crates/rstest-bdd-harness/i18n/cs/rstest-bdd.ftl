step-error-missing-fixture = Chybí fixtura „{ $name }“ typu „{ $ty }“ pro funkci kroku „{ $step }“
step-error-execution = Chyba při provádění kroku „{ $pattern }“ pomocí funkce „{ $function }“: { $message }
step-error-panic = Panika v kroku „{ $pattern }“, funkce „{ $function }“: { $message }
step-error-docstring-decode = Dekódování docstringu selhalo u kroku „{ $pattern }“ přes funkci „{ $function }“ dekodérem „{ $decoder }“: { $message }
step-keyword-parse-error = neplatné klíčové slovo kroku: { $keyword }
unsupported-step-type = typ kroku není podporován: { $step_type }
placeholder-pattern-mismatch = vzor neodpovídá
placeholder-invalid-placeholder = neplatná syntaxe zástupného symbolu: { $details }
placeholder-invalid-pattern = neplatný vzor kroku: { $pattern }
placeholder-syntax = neplatná syntaxe zástupného symbolu: { $details }
placeholder-syntax-detail = { $reason } na bajtu { $position } (počítáno od nuly){ $suffix }
placeholder-syntax-suffix = pro zástupný symbol „{ $placeholder }“
step-context-ambiguous-override = Nejednoznačné přepsání fixtury: více než jedna fixtura odpovídá type_id { $type_id }. Přepsání ignorováno.
panic-message-opaque-payload = <neprůhledná užitečná data paniky typu { $type }>
assert-step-ok-panic = krok vrátil chybu: { $error }
assert-step-err-success = krok neočekávaně uspěl
assert-step-err-missing-substring = chyba „{ $display }“ neobsahuje „{ $expected }“

assert-skip-not-skipped = očekávalo se, že { $target } zaznamená přeskočený výsledek
assert-skip-missing-message = očekávalo se, že { $target } poskytne zprávu o přeskočení obsahující '{ $expected }'
assert-skip-missing-substring = zpráva o přeskočení '{ $actual }' neobsahuje '{ $expected }'
assert-skip-unexpected-message = očekávalo se, že { $target } neposkytne zprávu o přeskočení
assert-skip-flag-mismatch = očekávalo se, že příznak '{ $flag }' pro { $target } bude { $expected }, ale byl { $actual }

execution-error-skip = Krok přeskočen{ $has_message ->
    *[no] {""}
    [yes] : { $message }
}
execution-error-step-not-found = Krok nenalezen na indexu { $index }: { $keyword } { $text } (feature: { $feature_path }, scénář: { $scenario_name })
execution-error-missing-fixtures = Krok „{ $step_pattern }“ (definován v { $step_location }) vyžaduje fixtury { $required }, ale následující chybí: { $missing }. Podrobnosti o požadovaných fixturách: { $missing_requirements }. Dostupné fixtury ze scénáře: { $available } { $has_suggestion ->
    [yes] Vyberte scénář podporovaný harness adaptérem, aby se vložil rstest_bdd_harness_context.
   *[no] {""}
} (feature: { $feature_path }, scénář: { $scenario_name })
execution-error-handler-failed = Krok selhal na indexu { $index }: { $keyword } { $text } - { $error } (feature: { $feature_path }, scénář: { $scenario_name })

failure-context-at = v { $location }
failure-context-docstring-at = v { $location } (docstring)

failure-context-rule = pravidlo: { $rule }
failure-context-scenario = scénář: { $scenario }
failure-context-example = příklad: { $example }
failure-context-step = krok: { $keyword } { $step }
failure-context-docstring-relative = poznámka: řádek a sloupec dekodéru, je-li nahlášen, jsou relativní ke normalizovanému a substituovanému tělu docstringu
