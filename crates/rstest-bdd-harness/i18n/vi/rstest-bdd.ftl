step-error-missing-fixture = Thiếu fixture « { $name } » có kiểu « { $ty } » cho hàm bước « { $step } »
step-error-execution = Lỗi khi thực thi bước « { $pattern } » thông qua hàm « { $function } »: { $message }
step-error-panic = Hoảng loạn trong bước « { $pattern } », hàm « { $function } »: { $message }
step-error-docstring-decode = Giải mã docstring cho bước « { $pattern } » qua hàm « { $function } » với bộ giải mã « { $decoder } » thất bại: { $message }
step-keyword-parse-error = từ khóa bước không hợp lệ: { $keyword }
unsupported-step-type = kiểu bước không được hỗ trợ: { $step_type }
placeholder-pattern-mismatch = mẫu không khớp
placeholder-invalid-placeholder = cú pháp placeholder không hợp lệ: { $details }
placeholder-invalid-pattern = mẫu bước không hợp lệ: { $pattern }
placeholder-syntax = cú pháp placeholder không hợp lệ: { $details }
placeholder-syntax-detail = { $reason } tại byte { $position } (đếm từ 0){ $suffix }
placeholder-syntax-suffix = cho placeholder « { $placeholder } »
step-context-ambiguous-override = Ghi đè fixture mơ hồ: nhiều hơn một fixture khớp với type_id { $type_id }. Bỏ qua ghi đè.
panic-message-opaque-payload = <payload panic không thể gỡ lỗi của kiểu { $type }>
assert-step-ok-panic = bước trả về lỗi: { $error }
assert-step-err-success = bước thành công ngoài mong đợi
assert-step-err-missing-substring = lỗi « { $display } » không chứa « { $expected } »

assert-skip-not-skipped = mong đợi { $target } được ghi nhận là bị bỏ qua
assert-skip-missing-message = mong đợi { $target } cung cấp thông báo bỏ qua chứa '{ $expected }'
assert-skip-missing-substring = thông báo bỏ qua '{ $actual }' không chứa '{ $expected }'
assert-skip-unexpected-message = mong đợi { $target } không cung cấp thông báo bỏ qua
assert-skip-flag-mismatch = mong đợi cờ '{ $flag }' của { $target } là { $expected }, nhưng thực tế là { $actual }

execution-error-skip = Bước đã bỏ qua{ $has_message ->
    *[no] {""}
    [yes] : { $message }
}
execution-error-step-not-found = Không tìm thấy bước tại chỉ mục { $index }: { $keyword } { $text } (tính năng: { $feature_path }, kịch bản: { $scenario_name })
execution-error-missing-fixtures = Bước « { $step_pattern } » (định nghĩa tại { $step_location }) yêu cầu fixture { $required }, nhưng các fixture sau bị thiếu: { $missing }. Chi tiết fixture được yêu cầu: { $missing_requirements }. Fixture có sẵn từ kịch bản: { $available } { $has_suggestion ->
    [yes] Chọn một kịch bản được harness hỗ trợ để rstest_bdd_harness_context được chèn vào.
   *[no] {""}
} (tính năng: { $feature_path }, kịch bản: { $scenario_name })
execution-error-handler-failed = Bước thất bại tại chỉ mục { $index }: { $keyword } { $text } - { $error } (tính năng: { $feature_path }, kịch bản: { $scenario_name })

failure-context-at = tại { $location }
failure-context-docstring-at = tại { $location } (docstring)

failure-context-rule = quy tắc: { $rule }
failure-context-scenario = kịch bản: { $scenario }
failure-context-example = ví dụ: { $example }
failure-context-step = bước: { $keyword } { $step }
failure-context-docstring-relative = ghi chú: dòng và cột do bộ giải mã báo cáo là tương đối so với phần thân docstring đã chuẩn hóa và thay thế
