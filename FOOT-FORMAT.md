# DICOMcraft Foot · Heel measurements and FOOT v1

## 좌우와 부호

발꿈치를 아래로 향하게 한 카드 생성 시점의 화면이 기준입니다. 좌우 표식으로 환자의 오른쪽이 어느 방향인지 확인한 뒤, 측정하는 발을 지정합니다. M 표시는 해당 발의 내측입니다. 보기에서 회전하거나 반전해도 기존 카드의 해부학적 방향은 바뀌지 않습니다.

| 환자 오른쪽이 향하는 방향 | 측정 발 | 화면 내측 | 화면 외측 |
| --- | --- | --- | --- |
| 왼쪽 | Rt | 오른쪽 | 왼쪽 |
| 왼쪽 | Lt | 왼쪽 | 오른쪽 |
| 오른쪽 | Rt | 왼쪽 | 오른쪽 |
| 오른쪽 | Lt | 오른쪽 | 왼쪽 |

각도와 거리는 외반을 양수, 내반을 음수로 표시합니다. 논문마다 부호가 다를 수 있어 연구 간 비교 전에 기준을 확인해야 합니다. [Choi와 Lee의 각도와 비율 정의](https://ecios.org/DOIx.php?id=10.4055%2Fcios.2017.9.2.232)와 [Polichetti 등의 거리 정의](https://pmc.ncbi.nlm.nih.gov/articles/PMC9857373/)를 참고했습니다. [반대 부호를 사용한 연구](https://pmc.ncbi.nlm.nih.gov/articles/PMC11355857/)도 있습니다.

- **HAA**는 경골과 종골의 위·아래 중점으로 각각 구성한 아래 방향 축 사이의 유향각입니다. 경골축에 비해 종골축이 아래로 갈수록 외측으로 기울면 양수입니다.
- **HMA**는 종골 최하점에서 경골축으로 내린 수선의 길이입니다. 최하점이 축의 외측이면 양수입니다. mm 값을 10으로 나누어 cm로 표시합니다. 경골축이 기울어져 있으면 화면 가로 거리와 차이가 납니다.
- **HAR**은 종골 내측 경계에서 외측으로 향하는 방향을 양의 방향으로 정의하고, 내측 경계에서 경골축 교점까지의 유향 수평거리를 전체 수평 폭으로 나눕니다. 두 끝점의 평균 높이를 사용합니다. 내측 경계 0, 중앙 0.5, 외측 경계 1입니다. 교점이 내측 경계 밖이면 음수, 외측 경계 밖이면 1보다 큽니다. HAA와 HMA의 부호를 HAR에 적용하지 않습니다. 하단 두 점을 사용한 값은 추정치입니다.
- DICOM의 행·열 간격이 다르면 물리 좌표로 각도와 거리를 계산합니다. JPG와 간격이 없는 영상은 정사각형 픽셀을 가정합니다. JPG 보정은 균일한 확대율만 보정하므로 비균일 변형과 투영 왜곡은 남습니다.

## Storage

A FOOT file is a ZIP32 archive using the HIP ZIP codec. The limit is 256 MiB each for archive size and combined extracted size. It contains original images and identifying data without encryption. Do not publish clinical archives.

- `manifest.json` contains UTF-8 JSON with version 1, patient information, source names and frame counts, view state, cards, JPEG scales, annotations and sign convention.
- `images/00000.dcm` or `images/00000.jpg` contains the original bytes of the first instance. Indices are zero-based. Frames are flattened in instance order. Extraction uses generated paths.
- Each card entry is a tuple of frame index, editable card and derived results. The card holds side, patient-right direction, view basis, creation timestamp, note and four landmark arrays in tibia, hindfoot, lowest point, maximum width order. The basis applies quarter turns and reflections about the origin without translation. Results are recalculated on display. Null results are unavailable.
- Scales are pairs of frame index and millimetres per pixel. DICOM spacing comes from the source. The filename includes patient name or source stem, ID, birth date, age, sex, acquisition date, sides, image and card counts, and save time. Missing fields use NA.


- The optional card flag `replace_lower` defaults to false. A complete maximum-width pair always takes priority for HAR. When the flag is true the same pair also replaces the lower hindfoot landmarks for HAA. Both original and replacement pairs are retained.

[좌우 발 비교와 추적을 위한 온톨로지 사용법](FOOT-ONTOLOGY.md)

- Optional `reviews` on each card is ordered by confirmation. Each review stores a stable card ID, UTC confirmation time, formula version, code-based patient/visit link, protocol, load, reader, role, event and outcome notes, side and direction, basis, landmark snapshot, lower-axis method, row/column scale and results. Older files open without reviews. Older applications may drop this field when saving.
- The latest review must match the current landmarks and scale to participate. Insight recomputes comparison values from the open cards. History is local to the file and is not a signed audit log.
