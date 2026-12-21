use super::*;
use crate::Role;
use crate::storage::PERSISTENT_THRESHOLD;
use crate::types::DataKey;
use soroban_sdk::testutils::storage::Persistent;

// ─── Issue #178: Role-based access control ───────────────────────────────────

#[test]
fn verifier_manager_can_add_and_remove_verifiers_but_cannot_slash_or_change_admin() {
    let s = Setup::new();
    let manager = Address::generate(&s.env);
    let candidate = Address::generate(&s.env);

    assert!(!s.client.has_role(&Role::VerifierManager, &manager));
    assert!(s.client.has_role(&Role::Admin, &s.admin));

    s.client.grant_role(&Role::VerifierManager, &manager);
    assert!(s.client.has_role(&Role::VerifierManager, &manager));

    // VerifierManager adds verifier without admin rights
    s.client.add_verifier(&manager, &candidate);
    assert!(s.client.is_verifier(&candidate));

    // VerifierManager cannot slash verifier
    let bonded = s.bonded_verifier(1_000, 400);
    let id = s.campaign();
    assert_eq!(
        s.client.try_slash_verifier(&manager, &bonded, &id, &100),
        Err(Ok(Error::Unauthorized))
    );

    // VerifierManager cannot transfer admin (requires primary admin auth)
    let auth = MockAuth {
        address: &manager,
        invoke: &MockAuthInvoke {
            contract: &s.client.address,
            fn_name: "set_admin",
            args: (manager.clone(),).into_val(&s.env),
            sub_invokes: &[],
        },
    };
    let res = s.client.mock_auths(&[auth]).try_set_admin(&manager);
    assert!(res.is_err());
    assert_eq!(s.client.admin(), s.admin);

    // VerifierManager can remove verifier
    s.client.remove_verifier(&manager, &candidate);
    assert!(!s.client.is_verifier(&candidate));

    // Revocation immediately prevents further privileged execution
    s.client.revoke_role(&Role::VerifierManager, &manager);
    assert!(!s.client.has_role(&Role::VerifierManager, &manager));
    assert_eq!(
        s.client.try_add_verifier(&manager, &candidate),
        Err(Ok(Error::Unauthorized))
    );
    assert_eq!(
        s.client.try_remove_verifier(&manager, &s.verifier),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn slasher_can_slash_but_cannot_change_admin_and_revoke_blocks_slashing() {
    let s = Setup::new();
    let slasher = Address::generate(&s.env);
    let stranger = Address::generate(&s.env);
    let v = s.bonded_verifier(1_000, 400);
    let id = s.campaign_for(&v);
    let donor = s.donor(100);
    s.client.donate(&donor, &id, &100);

    // Non-slasher attempting slash_verifier gets Unauthorized
    assert_eq!(
        s.client.try_slash_verifier(&stranger, &v, &id, &100),
        Err(Ok(Error::Unauthorized))
    );

    // Grant Slasher role to account B
    s.client.grant_role(&Role::Slasher, &slasher);
    assert!(s.client.has_role(&Role::Slasher, &slasher));

    // Account B can slash
    s.client.slash_verifier(&slasher, &v, &id, &150);
    assert_eq!(s.client.get_verifier_bond(&v).unwrap().remaining, 250);
    assert_eq!(s.client.slashed_recovery(&id), 150);

    // Account B cannot add/remove verifiers
    let candidate = Address::generate(&s.env);
    assert_eq!(
        s.client.try_add_verifier(&slasher, &candidate),
        Err(Ok(Error::Unauthorized))
    );

    // Account B cannot change admin or grant roles
    let auth_admin = MockAuth {
        address: &slasher,
        invoke: &MockAuthInvoke {
            contract: &s.client.address,
            fn_name: "set_admin",
            args: (slasher.clone(),).into_val(&s.env),
            sub_invokes: &[],
        },
    };
    assert!(
        s.client
            .mock_auths(&[auth_admin])
            .try_set_admin(&slasher)
            .is_err()
    );
    assert_eq!(s.client.admin(), s.admin);

    let auth_grant = MockAuth {
        address: &slasher,
        invoke: &MockAuthInvoke {
            contract: &s.client.address,
            fn_name: "grant_role",
            args: (Role::Slasher, stranger.clone()).into_val(&s.env),
            sub_invokes: &[],
        },
    };
    assert!(
        s.client
            .mock_auths(&[auth_grant])
            .try_grant_role(&Role::Slasher, &stranger)
            .is_err()
    );

    // Revoke role -> B can no longer slash
    s.client.revoke_role(&Role::Slasher, &slasher);
    assert!(!s.client.has_role(&Role::Slasher, &slasher));
    assert_eq!(
        s.client.try_slash_verifier(&slasher, &v, &id, &50),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn role_admin_delegation_and_self_rejection() {
    let s = Setup::new();
    let co_admin = Address::generate(&s.env);
    let candidate = Address::generate(&s.env);

    // Contract address cannot be granted a role
    assert_eq!(
        s.client.try_grant_role(&Role::Slasher, &s.client.address),
        Err(Ok(Error::Unauthorized))
    );

    // Delegated Role::Admin can execute verifier and slashing actions
    s.client.grant_role(&Role::Admin, &co_admin);
    assert!(s.client.has_role(&Role::Admin, &co_admin));
    s.client.add_verifier(&co_admin, &candidate);
    assert!(s.client.is_verifier(&candidate));

    let id = s.campaign();
    s.client.cancel_campaign(&co_admin, &id);
    assert_eq!(s.client.get_campaign(&id).status, CampaignStatus::Cancelled);

    s.client.revoke_role(&Role::Admin, &co_admin);
    assert!(!s.client.has_role(&Role::Admin, &co_admin));
    assert_eq!(
        s.client
            .try_add_verifier(&co_admin, &Address::generate(&s.env)),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn role_entry_ttl_is_extended_on_write_and_read() {
    let s = Setup::new();
    let manager = Address::generate(&s.env);
    s.client.grant_role(&Role::VerifierManager, &manager);

    let key = DataKey::Role(Role::VerifierManager, manager.clone());
    let initial_ttl = s.env.as_contract(&s.client.address, || {
        s.env.storage().persistent().get_ttl(&key)
    });
    assert!(initial_ttl >= PERSISTENT_THRESHOLD);

    s.env
        .ledger()
        .set_sequence_number(s.env.ledger().sequence() + 10 * 17_280);
    let aged_ttl = s.env.as_contract(&s.client.address, || {
        s.env.storage().persistent().get_ttl(&key)
    });
    assert!(aged_ttl < PERSISTENT_THRESHOLD);

    assert!(s.client.has_role(&Role::VerifierManager, &manager));
    let refreshed_ttl = s.env.as_contract(&s.client.address, || {
        s.env.storage().persistent().get_ttl(&key)
    });
    assert!(refreshed_ttl >= PERSISTENT_THRESHOLD);
}

// ── Manager profile authority and config guards (#335, #336, #341) ─────────
#[test]
fn verifier_manager_can_set_profiles_and_strangers_cannot() {
    let s = Setup::new();
    let manager = Address::generate(&s.env);
    s.client.grant_role(&Role::VerifierManager, &manager);
    let uri = String::from_str(&s.env, "ipfs://managed-profile");
    s.client.set_verifier_profile(&manager, &s.verifier, &uri);
    assert_eq!(s.client.verifier_profile(&s.verifier), Some(uri));
    let stranger = Address::generate(&s.env);
    let other = String::from_str(&s.env, "ipfs://denied");
    assert_eq!(
        s.client.try_set_verifier_profile(&stranger, &s.verifier, &other),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn verifier_profiles_are_cleared_on_removal_and_deregistration() {
    let s = Setup::new();
    let uri = String::from_str(&s.env, "ipfs://going-away");
    s.client.set_verifier_profile(&s.admin, &s.verifier, &uri);
    assert_eq!(s.client.verifier_profile(&s.verifier), Some(uri));
    s.client.remove_verifier(&s.admin, &s.verifier);
    assert_eq!(s.client.verifier_profile(&s.verifier), None);
    s.client.add_verifier(&s.admin, &s.verifier);
    let uri2 = String::from_str(&s.env, "ipfs://again");
    s.client.set_verifier_profile(&s.admin, &s.verifier, &uri2);
    s.client.deregister_verifier(&s.verifier, &s.verifier);
    assert_eq!(s.client.verifier_profile(&s.verifier), None);
}

#[test]
fn non_zero_platform_fee_requires_a_configured_treasury() {
    let s = Setup::new();
    assert_eq!(
        s.client.try_set_platform_fee(&100),
        Err(Ok(Error::Unauthorized))
    );
    s.client.set_platform_fee(&0);
    let treasury = Address::generate(&s.env);
    s.client.set_treasury(&treasury);
    s.client.set_platform_fee(&100);
    assert_eq!(s.client.platform_fee(), 100);
}
