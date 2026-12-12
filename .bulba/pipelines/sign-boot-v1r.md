# sign-boot reverify v1 — claims against code tests tampering

Findings none blocking. test/secureboot.sh:72-73,103 additions only; sign-secureboot.sh:9,417 env redirect shared default-sign loop; mkiso-uefi.sh:15,43-45 explicit-path signing remains. Real artifact arrived unsigned authorized baseline --sign-efi applied before invariance test.

Agent: v1
Status: PASS
Evidence: bash -n sign-secureboot/mkiso-uefi/test all3 BASH_N_OK (sh -n OK); BEFORE real sha f726ef07…408 count0 sbverify --cert keys/db.crt exit1 failed; /tmp copy --sign-efi exit0 count1 cert OK issuer/subject /CN=BulbaOS db re-sign count1 cert OK; baseline real --sign-efi exit0 sha 2347f388…63b count1 cert OK; sh test/secureboot.sh exit0 "secureboot tests passed" 0 fail/0 skip log temp signed x2; AFTER sha 2347f388…63b SHA_UNCHANGED_OK count1 cert OK issuer /CN=BulbaOS db; missing-sbsign fixture PATH=minbin exit1 out.iso ABSENT efi.img ABSENT; git diff HEAD test/secureboot.sh +3/-0 only (:72-73,103) no weakened/deleted/skipped verify_efi unchanged :21-25.
Issues: none
