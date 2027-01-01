step-error-missing-fixture = التجهيز « { $name } » من النوع « { $ty } » مفقود لدالة الخطوة « { $step } »
step-error-execution = حدث خطأ أثناء تنفيذ الخطوة « { $pattern } » عبر الدالة « { $function } »: { $message }
step-error-panic = ذعر في الخطوة « { $pattern } »، الدالة « { $function } »: { $message }
step-error-docstring-decode = فشل فك ترميز سلسلة التوثيق للخطوة « { $pattern } » عبر الدالة « { $function } » باستخدام الفاك « { $decoder } »: { $message }
step-keyword-parse-error = كلمة خطوة مفتاحية غير صالحة: { $keyword }
unsupported-step-type = نوع خطوة غير مدعوم: { $step_type }
placeholder-pattern-mismatch = عدم تطابق في النمط
placeholder-invalid-placeholder = صياغة عنصر نائب غير صالحة: { $details }
placeholder-invalid-pattern = نمط خطوة غير صالح: { $pattern }
placeholder-syntax = صياغة عنصر نائب غير صالحة: { $details }
placeholder-syntax-detail = { $reason } عند البايت { $position } (يبدأ العد من الصفر){ $suffix }
placeholder-syntax-suffix = للعنصر النائب « { $placeholder } »
step-context-ambiguous-override = تجاوز تجهيز ملتبس: أكثر من تجهيز واحد يطابق type_id { $type_id }. تم تجاهل التجاوز.
panic-message-opaque-payload = <حمولة ذعر غير قابلة للتصحيح من النوع { $type }>
assert-step-ok-panic = أعادت الخطوة خطأً: { $error }
assert-step-err-success = نجحت الخطوة على نحو غير متوقع
assert-step-err-missing-substring = الخطأ « { $display } » لا يحتوي على « { $expected } »

assert-skip-not-skipped = كان من المتوقع أن يسجّل { $target } نتيجةً متخطّاة
assert-skip-missing-message = كان من المتوقع أن يوفّر { $target } رسالة تخطي تحتوي على « { $expected } »
assert-skip-missing-substring = رسالة التخطي « { $actual } » لا تحتوي على « { $expected } »
assert-skip-unexpected-message = كان من المتوقع ألا يقدّم { $target } رسالة تخطي
assert-skip-flag-mismatch = كان من المتوقع أن يكون علم { $target } « { $flag } » مساويًا لـ { $expected }، لكنه كان { $actual }

execution-error-skip = تم تخطّي الخطوة{ $has_message ->
    *[no] {""}
    [yes] : { $message }
}
execution-error-step-not-found = لم يتم العثور على الخطوة عند الفهرس { $index }: { $keyword } { $text } (الميزة: { $feature_path }، السيناريو: { $scenario_name })
execution-error-missing-fixtures = الخطوة « { $step_pattern } » (المعرّفة في { $step_location }) تتطلب التجهيزات { $required }، لكن التالية مفقودة: { $missing }. تفاصيل التثبيتات المطلوبة: { $missing_requirements }. التجهيزات المتاحة من السيناريو: { $available } { $has_suggestion ->
    [yes] اختر سيناريو مدعومًا بالحزمة الاختبارية حتى يتم إدراج rstest_bdd_harness_context.
   *[no] {""}
} (الميزة: { $feature_path }، السيناريو: { $scenario_name })
execution-error-handler-failed = فشلت الخطوة عند الفهرس { $index }: { $keyword } { $text } - { $error } (الميزة: { $feature_path }، السيناريو: { $scenario_name })

failure-context-at = عند { $location }
failure-context-docstring-at = عند { $location } (سلسلة التوثيق)

failure-context-rule = قاعدة: { $rule }
failure-context-scenario = سيناريو: { $scenario }
failure-context-example = مثال: { $example }
failure-context-step = خطوة: { $keyword } { $step }
failure-context-docstring-relative = ملاحظة: سطر وعمود المُفكِّك، إذا أُبلِغ عنهما، نسبيان إلى جسم سلسلة التوثيق المُطبَّع والمُستبدَل
