step-error-missing-fixture = Hiányzik a „{ $name }” nevű „{ $ty }” típusú fixtúra a „{ $step }” lépésfüggvényhez
step-error-execution = Hiba történt a „{ $pattern }” lépés végrehajtása közben a „{ $function }” függvénnyel: { $message }
step-error-panic = Pánik a „{ $pattern }” lépésben, „{ $function }” függvény: { $message }
step-error-docstring-decode = A docstring dekódolása meghiúsult a(z) „{ $pattern }” lépésben a(z) „{ $function }” függvényen keresztül a(z) „{ $decoder }” dekóderrel: { $message }
step-keyword-parse-error = érvénytelen lépéskulcsszó: { $keyword }
unsupported-step-type = nem támogatott lépéstípus: { $step_type }
placeholder-pattern-mismatch = a minta nem egyezik
placeholder-invalid-placeholder = érvénytelen helyőrző-szintaxis: { $details }
placeholder-invalid-pattern = érvénytelen lépésminta: { $pattern }
placeholder-syntax = érvénytelen helyőrző-szintaxis: { $details }
placeholder-syntax-detail = { $reason } a { $position }. bájtnál (nulláról induló indexelés){ $suffix }
placeholder-syntax-suffix = a „{ $placeholder }” helyőrzőhöz
step-context-ambiguous-override = Zavaros fixtúrafelülírás: egynél több fixtúra illeszkedik a type_id { $type_id } értékére. A felülírást figyelmen kívül hagytuk.
panic-message-opaque-payload = <nem debugolható pánik-hasznos teher { $type } típusból>
assert-step-ok-panic = a lépés hibát adott vissza: { $error }
assert-step-err-success = a lépés váratlanul sikeres volt
assert-step-err-missing-substring = a „{ $display }” hiba nem tartalmazza a „{ $expected }” értéket

assert-skip-not-skipped = elvártuk, hogy { $target } rögzíti az átugrott eredményt
assert-skip-missing-message = elvártuk, hogy { $target } olyan kihagyási üzenetet adjon, amely tartalmazza a '{ $expected }' értéket
assert-skip-missing-substring = a kihagyási üzenet '{ $actual }' nem tartalmazza a '{ $expected }' értéket
assert-skip-unexpected-message = elvártuk, hogy { $target } ne adjon kihagyási üzenetet
assert-skip-flag-mismatch = elvártuk, hogy { $target } '{ $flag }' jelzője { $expected } legyen, de { $actual } volt

execution-error-skip = Lépés kihagyva{ $has_message ->
    *[no] {""}
    [yes] : { $message }
}
execution-error-step-not-found = A(z) { $index } indexű lépés nem található: { $keyword } { $text } (funkció: { $feature_path }, forgatókönyv: { $scenario_name })
execution-error-missing-fixtures = A(z) „{ $step_pattern }” lépés ({ $step_location } helyen meghatározva) fixtúrákat igényel: { $required }, de a következők hiányoznak: { $missing }. A kért fixtúrák részletei: { $missing_requirements }. Elérhető fixtúrák a forgatókönyvből: { $available } { $has_suggestion ->
    [yes] Válasszon harness által támogatott forgatókönyvet, hogy az rstest_bdd_harness_context bekerüljön.
   *[no] {""}
} (funkció: { $feature_path }, forgatókönyv: { $scenario_name })
execution-error-handler-failed = A(z) { $index } indexű lépés sikertelen: { $keyword } { $text } - { $error } (funkció: { $feature_path }, forgatókönyv: { $scenario_name })

failure-context-at = itt: { $location }
failure-context-docstring-at = itt: { $location } (docstring)

failure-context-rule = szabály: { $rule }
failure-context-scenario = forgatókönyv: { $scenario }
failure-context-example = példa: { $example }
failure-context-step = lépés: { $keyword } { $step }
failure-context-docstring-relative = megjegyzés: a dekóder által jelentett sor és oszlop a normalizált, helyettesített docstring-törzsre vonatkozik
